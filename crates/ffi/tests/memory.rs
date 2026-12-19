//! The memory file: loaded at start, saved atomically and only when it changed.

use std::fs;
use std::path::{Path, PathBuf};

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::session::{Key, Session};
use kunchai_ffi::host::{EngineKind, Env, Host, Options, memory_path};
use kunchai_ffi::{
    engine_from_host, kunchai_engine_free, kunchai_engine_save_error, kunchai_engine_save_memory,
    kunchai_session_commit, kunchai_session_free, kunchai_session_key, kunchai_session_new,
    kunchai_session_reset, kunchai_session_select, kunchai_session_set_learning,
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
            ..Conversion::default()
        }
    }

    fn learn(
        &mut self,
        latin: &str,
        _left: &LeftContext,
        picked: &Candidate,
        _over: Option<&Candidate>,
    ) {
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
    // The second row, by its digit once the highlight has moved: a pick the session tells
    // the engine about.
    session.handle_key(Key::Down, host.engine());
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
    assert_eq!(host.memory_error(), "");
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
    fs::write(&path, "kon\txkon\nmai\txmai\n").unwrap();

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
        // mem-4: the same failure again is not reported again.
        for _ in 0..3 {
            assert!(!kunchai_engine_save_memory(engine));
            assert_eq!(kunchai_engine_save_error(engine).len, 0);
        }
        // Once a save works, a later failure is reported again.
        fs::remove_file(data.join("kunchai")).unwrap();
        assert!(kunchai_engine_save_memory(engine));
        assert_eq!(kunchai_engine_save_error(engine).len, 0);
        kunchai_engine_free(engine);
    }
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
    assert_eq!(host.lexicon_error(), "");
    assert_eq!(host.memory_error(), "");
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
    let why = host.lexicon_error();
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
    let why = host.lexicon_error();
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
        host.lexicon_error()
            .starts_with(&format!("{}: ", named.display())),
        "{}",
        host.lexicon_error()
    );
}

// ---- A memory file that cannot be used as it is ---------------------------------------------

fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// True when this process can read a file it has no permission for (root), so permission
/// tests prove nothing.
fn permissions_are_ignored(dir: &Path) -> bool {
    let probe = dir.join("probe");
    fs::write(&probe, "x").unwrap();
    set_mode(&probe, 0o000);
    let ignored = fs::read(&probe).is_ok();
    set_mode(&probe, 0o600);
    fs::remove_file(&probe).unwrap();
    ignored
}

/// mem-1: a file that exists but cannot be read is moved aside whole, not replaced by the
/// next save.
#[test]
fn an_unreadable_memory_file_is_moved_aside_and_never_overwritten() {
    let data = scratch("unreadable");
    if permissions_are_ignored(&data) {
        return;
    }
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "kon\txkon\nmai\txmai\n").unwrap();
    set_mode(&path, 0o000);

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    let aside = data.join("kunchai/memory.tsv.unreadable-1");
    let why = host.memory_error().to_string();
    assert!(why.contains(path.to_str().unwrap()), "{why}");
    assert!(why.contains(aside.to_str().unwrap()), "{why}");
    pick(&mut host, "dee");
    assert!(host.save_memory().expect("save"));

    set_mode(&aside, 0o600);
    assert_eq!(
        fs::read_to_string(&aside).unwrap(),
        "kon\txkon\nmai\txmai\n"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "dee\txdee\n");
}

/// mem-1: when the file cannot even be moved aside, this process never writes it.
#[test]
fn an_unreadable_memory_file_that_cannot_be_moved_is_left_alone() {
    let data = scratch("stuck");
    if permissions_are_ignored(&data) {
        return;
    }
    let dir = data.join("kunchai");
    let path = memory_path(&data);
    fs::create_dir_all(&dir).unwrap();
    fs::write(&path, "kon\txkon\n").unwrap();
    set_mode(&path, 0o000);
    set_mode(&dir, 0o555);

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert!(host.memory_error().contains("could not be moved aside"));
    pick(&mut host, "dee");
    assert!(!host.save_memory().expect("nothing to write"));

    set_mode(&dir, 0o755);
    set_mode(&path, 0o600);
    assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\n");
    assert_eq!(files_in(&dir), ["memory.tsv"]);
}

/// A damaged file is kept aside, and what could be read of it is written back.
#[test]
fn a_damaged_memory_file_is_kept_aside_and_its_readable_lines_kept() {
    let data = scratch("damaged");
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "kon\txkon\ngarbage line\n").unwrap();

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert!(
        host.memory_error().contains("1 of its 2 lines"),
        "{}",
        host.memory_error()
    );
    // Written even though nothing new was learned, so the readable part is not lost.
    assert!(host.save_memory().expect("save"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\n");
    assert_eq!(
        fs::read_to_string(data.join("kunchai/memory.tsv.unreadable-1")).unwrap(),
        "kon\txkon\ngarbage line\n"
    );

    // Bytes that are not text are kept aside too, with the next free name.
    fs::write(&path, b"\xff\xfe\x00").unwrap();
    let host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert!(host.memory_error().contains("not UTF-8"));
    assert!(data.join("kunchai/memory.tsv.unreadable-2").exists());
}

// ---- How it is written ----------------------------------------------------------------------

/// mem-2: a save keeps the file's permissions, and a new file is the user's alone.
#[test]
fn a_save_keeps_the_permissions_and_a_new_file_is_private() {
    let data = scratch("mode");
    let path = memory_path(&data);
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut host, "kon");
    assert!(host.save_memory().expect("save"));
    assert_eq!(mode(&path), 0o600);

    set_mode(&path, 0o640);
    pick(&mut host, "mai");
    assert!(host.save_memory().expect("save"));
    assert_eq!(mode(&path), 0o640);
}

/// mem-2: a memory file that is a symlink stays one, and its target gets the new text.
#[test]
fn a_save_follows_a_symlink() {
    let data = scratch("symlink");
    let dotfiles = data.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let target = dotfiles.join("memory.tsv");
    fs::write(&target, "kon\txkon\n").unwrap();
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut host, "mai");
    assert!(host.save_memory().expect("save"));
    assert!(
        fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "kon\txkon\nmai\txmai\n"
    );
    assert_eq!(files_in(&dotfiles), ["memory.tsv"]);
}

/// mem-3: two processes on one data home keep each other's picks.
#[test]
fn two_hosts_on_one_file_keep_each_others_picks() {
    let data = scratch("two");
    let path = memory_path(&data);
    let mut a = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    let mut b = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut a, "kon");
    assert!(a.save_memory().expect("save"));
    pick(&mut b, "dee");
    assert!(b.save_memory().expect("save"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\ndee\txdee\n");
    pick(&mut a, "mai");
    assert!(a.save_memory().expect("save"));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "kon\txkon\ndee\txdee\nmai\txmai\n"
    );
}

/// An engine whose export is counted.
#[derive(Default)]
struct CountsExports {
    inner: Remembers,
    exports: std::rc::Rc<std::cell::Cell<u32>>,
}

impl Convert for CountsExports {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        self.inner.convert(latin, left)
    }
    fn learn(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        over: Option<&Candidate>,
    ) {
        self.inner.learn(latin, left, picked, over);
    }
    fn export_memory(&self) -> String {
        self.exports.set(self.exports.get() + 1);
        self.inner.export_memory()
    }
    fn import_memory(&mut self, text: &str) {
        self.inner.import_memory(text);
    }
}

/// save-1: with nothing learned, a save is free: no export, no write.
#[test]
fn a_save_with_nothing_learned_does_no_work() {
    let data = scratch("cheap");
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "kon\txkon\n").unwrap();
    let engine = Box::<CountsExports>::default();
    let counter = engine.exports.clone();
    let mut host = Host::with_engine(engine, Some(path.clone()));
    let exports = || counter.get();
    let after_load = exports();
    // Accepting the first row many times, as a user mostly does, teaches nothing.
    let mut session = Session::new();
    for _ in 0..50 {
        for c in "kon".chars() {
            session.handle_key(Key::Char(c), host.engine());
        }
        session.handle_key(Key::Space, host.engine());
        assert!(!host.save_memory().expect("save"));
    }
    assert_eq!(exports(), after_load, "no export when nothing was learned");
    assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\n");
}

/// mem-4: a failed save names the file.
#[test]
fn a_failed_save_names_the_file() {
    let data = scratch("names");
    fs::write(data.join("kunchai"), "in the way").unwrap();
    let path = memory_path(&data);
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut host, "kon");
    let why = host.save_memory().unwrap_err().to_string();
    assert!(why.starts_with(path.to_str().unwrap()), "{why}");
}

// ---- The lexicon ----------------------------------------------------------------------------

/// The info line says which lexicon was loaded, how many words it has and how long it took.
#[test]
fn a_loaded_lexicon_is_described() {
    use kunchai_core::lexicon::LexiconBuilder;
    use kunchai_core::phon::{Coda, Glide, Onset, Syl, Tone, TonedReading, Vowel};
    let data = scratch("info");
    let mut builder = LexiconBuilder::new();
    builder.set_totals(100, 0);
    let khon = Syl::new(Onset::Kh, Glide::None, Vowel::O, false, Coda::N);
    builder
        .add_word(
            "คน",
            10,
            0,
            &[TonedReading {
                syls: vec![khon],
                tones: vec![Tone::Mid],
                penalty: 0.0,
            }],
        )
        .unwrap();
    let lexicon = data.join("lexicon.bin");
    fs::write(&lexicon, builder.build()).unwrap();
    let options = Options {
        kind: EngineKind::Lexicon,
        lexicon: Some(lexicon.clone()),
        data_home: Some(data.clone()),
    };
    let host = Host::open(&options, &Env::default());
    assert_eq!(host.lexicon_error(), "");
    let info = host.lexicon_info();
    assert!(
        info.starts_with(&format!("{}: 1 words, loaded in ", lexicon.display())),
        "{info}"
    );
    assert!(info.ends_with(" ms"), "{info}");
}

// ---- Second pass: damaged files at save time, links, the last sync ---------------------------

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// mem-6: a file another process replaced with one this process cannot fully read is kept
/// aside at save time too, and what could be read of it is merged, not dropped.
#[test]
fn a_damaged_file_found_at_save_is_kept_aside_and_merged() {
    let data = scratch("damaged-at-save");
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "kon\txkon\n").unwrap();
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert_eq!(host.memory_error(), "");

    // Another writer leaves a line this engine cannot read.
    fs::write(&path, "kao\txkao\na line from a newer format\n").unwrap();
    pick(&mut host, "sua");
    assert!(host.save_memory().expect("save"));
    let aside = data.join("kunchai/memory.tsv.unreadable-1");
    assert_eq!(
        fs::read_to_string(&aside).unwrap(),
        "kao\txkao\na line from a newer format\n"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "kao\txkao\nsua\txsua\n");
    let notice = host.take_save_notice().expect("the move is reported");
    assert!(notice.contains(aside.to_str().unwrap()), "{notice}");
    assert_eq!(host.take_save_notice(), None, "reported once");

    // Bytes that are not UTF-8: the text lines are kept, the file is kept aside.
    let mut bytes = b"\xff\xfe\n".to_vec();
    bytes.extend_from_slice("kao\txkao\n".as_bytes());
    fs::write(&path, &bytes).unwrap();
    pick(&mut host, "dee");
    assert!(host.save_memory().expect("save"));
    assert_eq!(
        fs::read(data.join("kunchai/memory.tsv.unreadable-2")).unwrap(),
        bytes
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "kao\txkao\ndee\txdee\n");
    assert!(host.take_save_notice().is_some());
}

/// mem-6 through the C ABI: the move at save time is logged like a failed save.
#[test]
fn a_damaged_file_found_at_save_is_reported_through_the_abi() {
    let data = scratch("damaged-at-save-abi");
    let path = memory_path(&data);
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    pick(&mut host, "kon");
    assert!(host.save_memory().expect("save"));
    fs::write(&path, "garbage\n").unwrap();
    pick(&mut host, "mai");
    let engine = engine_from_host(host);
    // SAFETY: a live engine made here; the string is read at once; freed once.
    unsafe {
        assert!(!kunchai_engine_save_memory(engine));
        let why = kunchai_engine_save_error(engine);
        let why = std::str::from_utf8(std::slice::from_raw_parts(why.ptr, why.len))
            .unwrap()
            .to_string();
        assert!(why.contains("memory.tsv.unreadable-1"), "{why}");
        kunchai_engine_free(engine);
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "mai\txmai\n");
}

/// mem-7: a symlink whose target is damaged stays a link; the target is moved aside beside
/// itself and the readable part written back through the link.
#[test]
fn a_damaged_symlink_target_is_kept_aside_beside_itself() {
    let data = scratch("damaged-link");
    let dotfiles = data.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let target = dotfiles.join("memory.tsv");
    fs::write(&target, "kon\txkon\ngarbage\n").unwrap();
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    let aside = dotfiles.join("memory.tsv.unreadable-1");
    assert!(
        host.memory_error().contains(aside.to_str().unwrap()),
        "{}",
        host.memory_error()
    );
    assert!(is_symlink(&path), "the link stays");
    pick(&mut host, "mai");
    assert!(host.save_memory().expect("save"));
    assert!(is_symlink(&path), "the link stays");
    assert_eq!(files_in(&data.join("kunchai")), ["memory.tsv"]);
    assert_eq!(fs::read_to_string(&aside).unwrap(), "kon\txkon\ngarbage\n");
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "kon\txkon\nmai\txmai\n"
    );
}

/// mem-7: a dangling symlink is followed: its target is created and the link stays.
#[test]
fn a_dangling_symlink_gets_its_target_written() {
    let data = scratch("dangling-link");
    let dotfiles = data.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let path = memory_path(&data);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // A relative link, as a dotfiles manager often makes.
    std::os::unix::fs::symlink("../dotfiles/memory.tsv", &path).unwrap();

    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert_eq!(host.memory_error(), "");
    pick(&mut host, "kon");
    assert!(host.save_memory().expect("save"));
    assert!(is_symlink(&path), "the link stays");
    assert_eq!(
        fs::read_to_string(dotfiles.join("memory.tsv")).unwrap(),
        "kon\txkon\n"
    );
    assert_eq!(files_in(&dotfiles), ["memory.tsv"]);
}

/// save-2: the last save syncs what earlier saves wrote, even when nothing changed since.
#[test]
fn the_last_save_syncs_a_file_written_earlier() {
    let data = scratch("sync");
    let path = memory_path(&data);
    let mut host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    assert!(host.is_synced(), "nothing written yet");
    pick(&mut host, "kon");
    assert!(host.save_memory().expect("save"));
    assert!(
        !host.is_synced(),
        "a routine save does not wait for the disk"
    );
    assert!(!host.save_memory_and_sync().expect("nothing new to write"));
    assert!(host.is_synced());
}

/// Offers `o<latin>` and `x<latin>` as [`Remembers`] does, and remembers every pick with the
/// word it followed, as a `latin<TAB>word before<TAB>text` line.
#[derive(Default)]
struct RemembersContext {
    lines: Vec<String>,
}

impl Convert for RemembersContext {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        Remembers::default().convert(latin, left)
    }

    fn learn(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        _over: Option<&Candidate>,
    ) {
        let before = left.last_word.as_deref().unwrap_or("");
        self.lines
            .push(format!("{latin}\t{before}\t{}", picked.text));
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

/// A pick applied again on top of another process's file keeps the word it was made after.
#[test]
fn a_pick_replayed_over_another_process_file_keeps_its_left_context() {
    let data = scratch("two-context");
    let path = memory_path(&data);
    let mut a = Host::with_engine(Box::<RemembersContext>::default(), Some(path.clone()));
    let mut b = Host::with_engine(Box::<RemembersContext>::default(), Some(path.clone()));
    // The other process writes first, so this one's save has to read the file and replay.
    pick(&mut b, "dee");
    assert!(b.save_memory().expect("save"));
    // A word accepted, then a pick after it.
    let mut session = Session::new();
    for c in "kon".chars() {
        session.handle_key(Key::Char(c), a.engine());
    }
    let accepted = session.handle_key(Key::Space, a.engine());
    assert_eq!(accepted.commit.as_deref(), Some("okon"));
    for c in "mai".chars() {
        session.handle_key(Key::Char(c), a.engine());
    }
    session.handle_key(Key::Down, a.engine());
    let picked = session.handle_key(Key::Char('2'), a.engine());
    assert_eq!(picked.commit.as_deref(), Some("xmai"));
    assert!(a.save_memory().expect("save"));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "dee\t\txdee\nmai\tokon\txmai\n"
    );
}

/// Types `latin` and commits the second row by a click, through the C ABI.
///
/// # Safety
/// `session` and `engine` are live.
unsafe fn click_second_row(
    session: *mut kunchai_ffi::KunchaiSession,
    engine: *mut kunchai_ffi::KunchaiEngine,
    latin: &str,
) -> String {
    // SAFETY: live per this function's contract; the commit is read before the next call.
    unsafe {
        for c in latin.chars() {
            assert!(kunchai_session_key(session, engine, 0, c as u32));
        }
        assert!(kunchai_session_select(session, engine, 1));
        let s = kunchai_session_commit(session);
        String::from_utf8(std::slice::from_raw_parts(s.ptr, s.len).to_vec()).unwrap()
    }
}

#[test]
fn a_session_with_learning_off_composes_and_teaches_nothing() {
    let data = scratch("no-learning");
    let path = memory_path(&data);
    let host = Host::with_engine(Box::<Remembers>::default(), Some(path.clone()));
    let engine = engine_from_host(host);
    // SAFETY: a live engine and session made here, each freed once.
    unsafe {
        let session = kunchai_session_new();
        kunchai_session_set_learning(session, false);
        assert_eq!(click_second_row(session, engine, "kon"), "xkon");
        // A reset keeps the setting.
        kunchai_session_reset(session);
        assert_eq!(click_second_row(session, engine, "mai"), "xmai");
        assert!(kunchai_engine_save_memory(engine));
        assert!(!path.exists(), "nothing was learned, so nothing is written");

        kunchai_session_set_learning(session, true);
        assert_eq!(click_second_row(session, engine, "kon"), "xkon");
        assert!(kunchai_engine_save_memory(engine));
        assert_eq!(fs::read_to_string(&path).unwrap(), "kon\txkon\n");
        kunchai_session_free(session);
        kunchai_engine_free(engine);
    }
}
