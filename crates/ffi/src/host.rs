//! The host side of the engine: finding and reading `lexicon.bin`, choosing the engine, and
//! keeping the user's memory file. Everything here is safe Rust; the C ABI in `lib.rs` wraps
//! it. Environment variables are read once into an [`Env`] and passed in, so tests can give
//! their own.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::engine::Engine;
use kunchai_core::toy::ToyEngine;

/// The environment variables the host reads.
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// `$KUNCHAI_LEXICON`: a lexicon file to use instead of searching.
    pub kunchai_lexicon: Option<OsString>,
    /// `$KUNCHAI_ENGINE`: `toy` picks the stand-in engine from `kunchai_core::toy`.
    pub kunchai_engine: Option<OsString>,
    pub xdg_data_home: Option<OsString>,
    pub xdg_data_dirs: Option<OsString>,
    pub home: Option<OsString>,
}

impl Env {
    /// The variables as the current process sees them.
    pub fn from_process() -> Env {
        Env {
            kunchai_lexicon: std::env::var_os("KUNCHAI_LEXICON"),
            kunchai_engine: std::env::var_os("KUNCHAI_ENGINE"),
            xdg_data_home: std::env::var_os("XDG_DATA_HOME"),
            xdg_data_dirs: std::env::var_os("XDG_DATA_DIRS"),
            home: std::env::var_os("HOME"),
        }
    }

    /// True when `$KUNCHAI_ENGINE` asks for the toy engine.
    pub fn wants_toy(&self) -> bool {
        self.kunchai_engine.as_deref() == Some("toy".as_ref())
    }

    /// The user's data directory: `$XDG_DATA_HOME` when it is an absolute path, else
    /// `$HOME/.local/share`. `None` when neither is known.
    pub fn data_home(&self) -> Option<PathBuf> {
        if let Some(dir) = self.xdg_data_home.as_deref().map(Path::new)
            && dir.is_absolute()
        {
            return Some(dir.to_path_buf());
        }
        let home = Path::new(self.home.as_deref()?);
        home.is_absolute().then(|| home.join(".local/share"))
    }

    /// The system data directories: the absolute entries of `$XDG_DATA_DIRS`, or
    /// `/usr/local/share` and `/usr/share` when it is unset or empty.
    pub fn data_dirs(&self) -> Vec<PathBuf> {
        let listed: Vec<PathBuf> = self
            .xdg_data_dirs
            .as_deref()
            .map(|dirs| {
                std::env::split_paths(dirs)
                    .filter(|dir| dir.is_absolute())
                    .collect()
            })
            .unwrap_or_default();
        if listed.is_empty() {
            vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ]
        } else {
            listed
        }
    }
}

/// Which engine to build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngineKind {
    /// The real engine over `lexicon.bin`, unless `$KUNCHAI_ENGINE` is `toy`.
    Lexicon,
    /// The stand-in engine from `kunchai_core::toy`, whatever the environment says.
    Toy,
}

/// What the caller of [`Host::open`] chose; `None` fields fall back to the environment.
#[derive(Clone, Debug)]
pub struct Options {
    pub kind: EngineKind,
    /// The lexicon file. When `None`: `$KUNCHAI_LEXICON`, then the search in
    /// [`lexicon_search_path`].
    pub lexicon: Option<PathBuf>,
    /// Stands in for `$XDG_DATA_HOME`: where `kunchai/memory.tsv` lives and the first place
    /// searched for `kunchai/lexicon.bin`.
    pub data_home: Option<PathBuf>,
}

/// Where the lexicon is looked for, in order, when no file is named:
/// `kunchai/lexicon.bin` under the data home, then under each system data directory.
pub fn lexicon_search_path(data_home: Option<&Path>, env: &Env) -> Vec<PathBuf> {
    data_home
        .map(Path::to_path_buf)
        .into_iter()
        .chain(env.data_dirs())
        .map(|dir| dir.join("kunchai").join("lexicon.bin"))
        .collect()
}

/// The lexicon file to load: the one named, else `$KUNCHAI_LEXICON`, else the first file of
/// the search path that exists. `Err` lists the places searched.
pub fn find_lexicon(
    named: Option<&Path>,
    data_home: Option<&Path>,
    env: &Env,
) -> Result<PathBuf, String> {
    if let Some(path) = named {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = env.kunchai_lexicon.as_deref().filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let searched = lexicon_search_path(data_home, env);
    searched
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            let places: Vec<String> = searched.iter().map(|p| p.display().to_string()).collect();
            format!("no lexicon.bin found; looked in {}", places.join(", "))
        })
}

/// The memory file under a data home.
pub fn memory_path(data_home: &Path) -> PathBuf {
    data_home.join("kunchai").join("memory.tsv")
}

/// An engine that offers nothing, so a session shows only the raw Latin row. Used when the
/// lexicon cannot be loaded.
#[derive(Debug, Default)]
pub struct NoEngine;

impl Convert for NoEngine {
    fn convert(&self, _latin: &str, _left: &LeftContext) -> Conversion {
        Conversion::default()
    }

    fn learn(&mut self, _latin: &str, _picked: &Candidate, _over: Option<&Candidate>) {}
}

/// An engine and the files it was loaded from. Shared by every session of the addon.
pub struct Host {
    convert: Box<dyn Convert>,
    /// Why something could not be loaded at creation; empty when everything loaded.
    load_error: String,
    memory: Option<MemoryFile>,
}

/// The memory file and the text it holds as far as this process knows.
struct MemoryFile {
    path: PathBuf,
    saved: String,
}

impl Host {
    /// Builds the engine `options` and `env` call for, and loads the user's memory into it.
    /// Never fails: when the lexicon cannot be loaded the engine offers nothing and
    /// [`Host::load_error`] says why.
    pub fn open(options: &Options, env: &Env) -> Host {
        let data_home = options.data_home.clone().or_else(|| env.data_home());
        let toy = options.kind == EngineKind::Toy || env.wants_toy();
        let (convert, load_error): (Box<dyn Convert>, String) = if toy {
            (Box::new(ToyEngine::new()), String::new())
        } else {
            match load_lexicon(options.lexicon.as_deref(), data_home.as_deref(), env) {
                Ok(engine) => (Box::new(engine), String::new()),
                Err(why) => (Box::new(NoEngine), why),
            }
        };
        let mut host = Host::with_engine(convert, data_home.as_deref().map(memory_path));
        if !load_error.is_empty() {
            host.add_load_error(load_error);
        }
        host
    }

    /// Wraps `convert`, loading memory from `memory` when that file exists.
    pub fn with_engine(convert: Box<dyn Convert>, memory: Option<PathBuf>) -> Host {
        let mut host = Host {
            convert,
            load_error: String::new(),
            memory: None,
        };
        if let Some(path) = memory {
            let saved = match fs::read(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    host.convert.import_memory(&text);
                    host.convert.export_memory()
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
                Err(e) => {
                    host.add_load_error(format!("{}: {e}", path.display()));
                    String::new()
                }
            };
            host.memory = Some(MemoryFile { path, saved });
        }
        host
    }

    fn add_load_error(&mut self, why: String) {
        if !self.load_error.is_empty() {
            self.load_error.push_str("; ");
        }
        self.load_error.push_str(&why);
    }

    /// Why the lexicon or the memory file could not be loaded; empty when both loaded.
    pub fn load_error(&self) -> &str {
        &self.load_error
    }

    /// The engine, for a session to use.
    pub fn engine(&mut self) -> &mut dyn Convert {
        self.convert.as_mut()
    }

    /// Writes the engine's memory to the memory file if it changed since it was loaded or last
    /// saved. Returns whether the file was written. The file is replaced atomically: the text
    /// goes to a temporary file in the same directory, which is then renamed over it.
    pub fn save_memory(&mut self) -> io::Result<bool> {
        let Some(memory) = &mut self.memory else {
            return Ok(false);
        };
        let text = self.convert.export_memory();
        if text == memory.saved {
            return Ok(false);
        }
        write_atomically(&memory.path, text.as_bytes())?;
        memory.saved = text;
        Ok(true)
    }
}

fn load_lexicon(
    named: Option<&Path>,
    data_home: Option<&Path>,
    env: &Env,
) -> Result<Engine, String> {
    let path = find_lexicon(named, data_home, env)?;
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Engine::new(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Replaces `path` with `bytes` so a reader sees either the old file or the new one whole.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("the memory file has no directory"))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("the memory file has no name"))?;
    let mut temp_name = OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(".{}.tmp", std::process::id()));
    let temp = dir.join(temp_name);
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env {
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        };
        Env {
            kunchai_lexicon: get("KUNCHAI_LEXICON"),
            kunchai_engine: get("KUNCHAI_ENGINE"),
            xdg_data_home: get("XDG_DATA_HOME"),
            xdg_data_dirs: get("XDG_DATA_DIRS"),
            home: get("HOME"),
        }
    }

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn data_home_prefers_an_absolute_xdg_data_home() {
        let e = env(&[("XDG_DATA_HOME", "/x/data"), ("HOME", "/home/u")]);
        assert_eq!(e.data_home(), Some(PathBuf::from("/x/data")));
    }

    #[test]
    fn data_home_falls_back_to_home_when_xdg_is_unset_empty_or_relative() {
        for xdg in [None, Some(""), Some("relative/dir")] {
            let mut pairs = vec![("HOME", "/home/u")];
            if let Some(xdg) = xdg {
                pairs.push(("XDG_DATA_HOME", xdg));
            }
            assert_eq!(
                env(&pairs).data_home(),
                Some(PathBuf::from("/home/u/.local/share")),
                "XDG_DATA_HOME={xdg:?}"
            );
        }
        assert_eq!(env(&[]).data_home(), None);
    }

    #[test]
    fn search_path_is_data_home_then_each_data_dir() {
        let e = env(&[
            ("HOME", "/home/u"),
            ("XDG_DATA_DIRS", "/opt/share:relative:/usr/share"),
        ]);
        assert_eq!(
            lexicon_search_path(e.data_home().as_deref(), &e),
            paths(&[
                "/home/u/.local/share/kunchai/lexicon.bin",
                "/opt/share/kunchai/lexicon.bin",
                "/usr/share/kunchai/lexicon.bin",
            ])
        );
    }

    #[test]
    fn search_path_defaults_the_data_dirs() {
        for dirs in [None, Some("")] {
            let mut pairs = vec![("XDG_DATA_HOME", "/d")];
            if let Some(dirs) = dirs {
                pairs.push(("XDG_DATA_DIRS", dirs));
            }
            let e = env(&pairs);
            assert_eq!(
                lexicon_search_path(e.data_home().as_deref(), &e),
                paths(&[
                    "/d/kunchai/lexicon.bin",
                    "/usr/local/share/kunchai/lexicon.bin",
                    "/usr/share/kunchai/lexicon.bin",
                ])
            );
        }
    }

    #[test]
    fn a_named_file_beats_kunchai_lexicon_which_beats_the_search() {
        let e = env(&[("KUNCHAI_LEXICON", "/env/lex.bin"), ("HOME", "/home/u")]);
        assert_eq!(
            find_lexicon(Some(Path::new("/named.bin")), None, &e),
            Ok(PathBuf::from("/named.bin"))
        );
        assert_eq!(
            find_lexicon(None, None, &e),
            Ok(PathBuf::from("/env/lex.bin"))
        );
    }

    #[test]
    fn a_failed_search_lists_every_place_it_looked() {
        let e = env(&[
            ("XDG_DATA_HOME", "/nonexistent-kunchai/home"),
            (
                "XDG_DATA_DIRS",
                "/nonexistent-kunchai/a:/nonexistent-kunchai/b",
            ),
        ]);
        let why = find_lexicon(None, e.data_home().as_deref(), &e).unwrap_err();
        assert_eq!(
            why,
            "no lexicon.bin found; looked in /nonexistent-kunchai/home/kunchai/lexicon.bin, \
             /nonexistent-kunchai/a/kunchai/lexicon.bin, /nonexistent-kunchai/b/kunchai/lexicon.bin"
        );
    }

    #[test]
    fn kunchai_engine_toy_is_recognised() {
        assert!(env(&[("KUNCHAI_ENGINE", "toy")]).wants_toy());
        assert!(!env(&[("KUNCHAI_ENGINE", "real")]).wants_toy());
        assert!(!env(&[]).wants_toy());
    }

    #[test]
    fn memory_lives_under_the_data_home() {
        assert_eq!(
            memory_path(Path::new("/d")),
            PathBuf::from("/d/kunchai/memory.tsv")
        );
    }
}
