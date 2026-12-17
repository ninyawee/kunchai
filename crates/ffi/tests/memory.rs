//! The memory file: loaded at start, saved atomically and only when it changed.

use std::fs;
use std::path::{Path, PathBuf};

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::session::{Key, Session};
use kunchai_ffi::host::{EngineKind, Env, Host, Options, memory_path};
use kunchai_ffi::{
    engine_from_host, kunchai_engine_free, kunchai_engine_save_error, kunchai_engine_save_memory,
};

/// A fresh directory for one test: under `$KUNCHAI_TEST_TMP` when set, else under cargo's
/// per-target temporary directory.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("KUNCHAI_TEST_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let dir = base.join(format!("memory-{name}-{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clear the scratch directory");
    }
    fs::create_dir_all(&dir).expect("make the scratch directory");
    dir
}

/// Offers two readings, `o<latin>` and `x<latin>`, and remembers every pick as a
/// `latin<TAB>text` line.
#[derive(Default)]
struct Remembers {
    lines: Vec<String>,
}

impl Convert for Remembers {
    fn convert(&self, latin: &str, _left: &LeftContext) -> Conversion {
        Conversion {
            full: ["o", "x"]
                .iter()
                .map(|mark| Candidate {
                    text: format!("{mark}{latin}"),
                    latin_len: latin.len(),
                    words: vec![],
                    cost: 0.0,
                })
                .collect(),
            prefix: vec![],
        }
    }

    fn learn(&mut self, latin: &str, picked: &Candidate, _over: Option<&Candidate>) {
        self.lines.push(format!("{latin}\t{}", picked.text));
    }

    fn export_memory(&self) -> String {
        self.lines.iter().map(|line| format!("{line}\n")).collect()
    }

    fn import_memory(&mut self, text: &str) {
        self.lines = text
            .lines()
            .filter(|line| line.contains('\t'))
            .map(str::to_string)
            .collect();
    }
}

/// Picks `x<latin>`, the second row, for `latin`.
fn pick(host: &mut Host, latin: &str) {
    let mut session = Session::new();
    for c in latin.chars() {
        session.handle_key(Key::Char(c), host.engine());
    }
    // The second row: a pick the session tells the engine about.
    let result = session.handle_key(Key::Char('2'), host.engine());
    assert_eq!(result.commit, Some(format!("x{latin}")));
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("readable directory")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn memory_round_trips_and_is_written_only_when_it_changed() {
    let data = scratch("roundtrip");
    let path = memory_path(&data);

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert_eq!(host.load_error(), "");
    assert!(
        !host.save_memory().expect("save"),
        "nothing learned, nothing written"
    );
    assert!(!path.exists());

    pick(&mut host, "kon");
    pick(&mut host, "mai");
    assert!(host.save_memory().expect("save"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\nmai\txmai\n");
    assert_eq!(
        files_in(&data.join("kunchai")),
        ["memory.tsv"],
        "no temporary file is left"
    );

    // Unchanged memory is not written again: a mark put in the file survives.
    fs::write(&path, "kon\txkon\nmai\txmai\n# mark\n").unwrap();
    assert!(!host.save_memory().expect("save"));
    assert!(fs::read_to_string(&path).unwrap().ends_with("# mark\n"));
    drop(host);

    // A new engine loads it.
    let mut again = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert_eq!(again.engine().export_memory(), "kon\txkon\nmai\txmai\n");
    assert!(
        !again.save_memory().expect("save"),
        "loaded memory counts as saved"
    );
    pick(&mut again, "dee");
    assert!(again.save_memory().expect("save"));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "kon\txkon\nmai\txmai\ndee\txdee\n"
    );
}

#[test]
fn engine_free_saves_memory() {
    let data = scratch("free");
    let path = memory_path(&data);
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut host, "kin");
    let engine = engine_from_host(host);
    // SAFETY: a live engine made here, freed once.
    unsafe { kunchai_engine_free(engine) };
    assert_eq!(fs::read_to_string(&path).unwrap(), "kin\txkin\n");
}

#[test]
fn a_failed_save_is_reported() {
    let data = scratch("unwritable");
    // A file where the kunchai directory should be.
    fs::write(data.join("kunchai"), "in the way").unwrap();
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(memory_path(&data)));
    pick(&mut host, "kon");
    assert!(host.save_memory().is_err());

    let engine = engine_from_host(host);
    // SAFETY: a live engine made here; the string is copied out at once; freed once.
    unsafe {
        assert!(!kunchai_engine_save_memory(engine));
        let why = kunchai_engine_save_error(engine);
        assert!(why.len > 0, "the failure says why");
        kunchai_engine_free(engine);
    }
}

#[test]
fn an_unreadable_memory_file_is_a_load_error() {
    let data = scratch("unreadable");
    let path = memory_path(&data);
    fs::create_dir_all(&path).unwrap();
    let host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert!(
        host.load_error().contains(path.to_str().unwrap()),
        "{}",
        host.load_error()
    );
}

#[test]
fn open_finds_memory_under_the_given_data_home() {
    let data = scratch("open");
    fs::create_dir_all(data.join("kunchai")).unwrap();
    fs::write(memory_path(&data), "anything\n").unwrap();
    let options = Options {
        kind: EngineKind::Toy,
        lexicon: None,
        data_home: Some(data.clone()),
    };
    let mut host = Host::open(&options, &Env::default());
    assert_eq!(host.load_error(), "");
    // The toy engine keeps no memory, so it never rewrites the user's file.
    assert!(!host.save_memory().expect("save"));
    assert_eq!(
        fs::read_to_string(memory_path(&data)).unwrap(),
        "anything\n"
    );
}

#[test]
fn open_without_a_lexicon_reports_where_it_looked() {
    let data = scratch("search");
    let env = Env {
        xdg_data_dirs: Some(data.join("system").into_os_string()),
        ..Env::default()
    };
    let options = Options {
        kind: EngineKind::Lexicon,
        lexicon: None,
        data_home: Some(data.clone()),
    };
    let host = Host::open(&options, &env);
    let why = host.load_error();
    assert!(why.starts_with("no lexicon.bin found"), "{why}");
    assert!(
        why.contains(&format!("{}/kunchai/lexicon.bin", data.display())),
        "{why}"
    );
    assert!(
        why.contains(&format!("{}/system/kunchai/lexicon.bin", data.display())),
        "{why}"
    );
}

#[test]
fn open_reads_a_found_lexicon_and_reports_why_it_failed() {
    let data = scratch("found");
    fs::create_dir_all(data.join("kunchai")).unwrap();
    let lexicon = data.join("kunchai/lexicon.bin");
    fs::write(&lexicon, b"garbage").unwrap();
    let options = Options {
        kind: EngineKind::Lexicon,
        lexicon: None,
        data_home: Some(data.clone()),
    };
    let host = Host::open(&options, &Env::default());
    let why = host.load_error();
    assert!(
        why.starts_with(&format!("{}: ", lexicon.display())),
        "{why}"
    );
}

#[test]
fn kunchai_lexicon_names_the_file() {
    let data = scratch("envlexicon");
    let named = data.join("elsewhere.bin");
    let env = Env {
        kunchai_lexicon: Some(named.clone().into_os_string()),
        ..Env::default()
    };
    let options = Options {
        kind: EngineKind::Lexicon,
        lexicon: None,
        data_home: Some(data.clone()),
    };
    let host = Host::open(&options, &env);
    assert!(
        host.load_error()
            .starts_with(&format!("{}: ", named.display())),
        "{}",
        host.load_error()
    );
}
