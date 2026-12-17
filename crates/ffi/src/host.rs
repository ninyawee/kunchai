//! The host side of the engine: finding and reading `lexicon.bin`, choosing the engine, and
//! keeping the user's memory file. Everything here is safe Rust; the C ABI in `lib.rs` wraps
//! it. Environment variables are read once into an [`Env`] and passed in, so tests can give
//! their own.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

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

    /// The variables as `get` gives them, for a caller with its own view of the environment
    /// (the command line's tests).
    pub fn from_fn(get: &dyn Fn(&str) -> Option<String>) -> Env {
        let var = |name: &str| get(name).map(OsString::from);
        Env {
            kunchai_lexicon: var("KUNCHAI_LEXICON"),
            kunchai_engine: var("KUNCHAI_ENGINE"),
            xdg_data_home: var("XDG_DATA_HOME"),
            xdg_data_dirs: var("XDG_DATA_DIRS"),
            home: var("HOME"),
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
/// the search path that exists. `Err` lists the places searched. This is the one place the
/// rule is written; the addon and the command line both call it.
pub fn find_lexicon(
    named: Option<&Path>,
    data_home: Option<&Path>,
    env: &Env,
) -> Result<PathBuf, String> {
    find_lexicon_where(named, data_home, env, &|path| path.is_file())
}

/// [`find_lexicon`], with `is_file` saying which files exist, for tests.
pub fn find_lexicon_where(
    named: Option<&Path>,
    data_home: Option<&Path>,
    env: &Env,
    is_file: &dyn Fn(&Path) -> bool,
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
        .find(|path| is_file(path))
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

    fn learn(
        &mut self,
        _latin: &str,
        _left: &LeftContext,
        _picked: &Candidate,
        _over: Option<&Candidate>,
    ) {
    }
}

/// One call to `learn`, kept until the next save so it can be applied again on top of what
/// another process wrote to the memory file meanwhile.
type Pick = (String, LeftContext, Candidate, Option<Candidate>);

/// The most picks kept between two saves. Past it the oldest are dropped: a merge with
/// another process's file then misses them, nothing worse.
const PICKS_KEPT: usize = 4096;

/// The engine, and the picks it learned since the memory file was last written.
struct Learning {
    inner: Box<dyn Convert>,
    since_save: Vec<Pick>,
    /// True when `learn` was called since the last save or load.
    changed: bool,
}

impl Convert for Learning {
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
        if self.since_save.len() == PICKS_KEPT {
            self.since_save.remove(0);
        }
        self.since_save.push((
            latin.to_string(),
            left.clone(),
            picked.clone(),
            over.cloned(),
        ));
        self.changed = true;
    }

    fn export_memory(&self) -> String {
        self.inner.export_memory()
    }

    fn import_memory(&mut self, text: &str) {
        self.inner.import_memory(text);
    }
}

/// An engine and the files it was loaded from. Shared by every session of the addon.
pub struct Host {
    convert: Learning,
    /// Why the lexicon could not be loaded; empty when it loaded (or the toy engine is used).
    lexicon_error: String,
    /// Which lexicon was loaded, its size and how long it took; empty when none was.
    lexicon_info: String,
    /// Why the memory file could not be used as it was; empty when it could.
    memory_error: String,
    /// See [`Host::take_save_notice`].
    save_notice: Option<String>,
    memory: Option<MemoryFile>,
}

/// The memory file and what this process last read from it or wrote to it.
struct MemoryFile {
    path: PathBuf,
    /// The text last read or written; `None` when the file must be written at the next save
    /// even if nothing changed (its readable part was kept after a bad file was moved aside).
    saved: Option<String>,
    /// The file as it was after that read or write, to notice another process writing it.
    seen: Option<Stamp>,
    /// The file a save wrote without waiting for the disk, until a save syncs it.
    unsynced: Option<PathBuf>,
}

/// Enough of a file's metadata to tell that it was replaced or written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_nsec: i64,
}

fn stamp(path: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(path).ok()?;
    Some(Stamp {
        dev: meta.dev(),
        ino: meta.ino(),
        len: meta.len(),
        mtime: meta.mtime(),
        mtime_nsec: meta.mtime_nsec(),
    })
}

impl Host {
    /// Builds the engine `options` and `env` call for, and loads the user's memory into it.
    /// Never fails: when the lexicon cannot be loaded the engine offers nothing and
    /// [`Host::lexicon_error`] says why. The toy engine and an engine with no lexicon keep no
    /// memory, so they never read or write the memory file.
    pub fn open(options: &Options, env: &Env) -> Host {
        let data_home = options.data_home.clone().or_else(|| env.data_home());
        let toy = options.kind == EngineKind::Toy || env.wants_toy();
        if toy {
            let mut host = Host::with_engine(Box::new(ToyEngine::new()), None);
            host.lexicon_info = "the toy engine, no lexicon".to_string();
            return host;
        }
        match load_lexicon(options.lexicon.as_deref(), data_home.as_deref(), env) {
            Ok((engine, info)) => {
                let mut host =
                    Host::with_engine(Box::new(engine), data_home.as_deref().map(memory_path));
                host.lexicon_info = info;
                host
            }
            Err(why) => {
                let mut host = Host::with_engine(Box::new(NoEngine), None);
                host.lexicon_error = why;
                host
            }
        }
    }

    /// Wraps `convert`, an engine that keeps memory, and loads memory from `memory` when
    /// that file exists. A file that cannot be read, or holds lines the engine cannot read,
    /// is moved aside (never overwritten) and [`Host::memory_error`] says so. If it cannot
    /// be moved aside, this process learns in memory only and never writes the file.
    pub fn with_engine(convert: Box<dyn Convert>, memory: Option<PathBuf>) -> Host {
        let mut host = Host {
            convert: Learning {
                inner: convert,
                since_save: Vec::new(),
                changed: false,
            },
            lexicon_error: String::new(),
            lexicon_info: String::new(),
            memory_error: String::new(),
            save_notice: None,
            memory: None,
        };
        if let Some(path) = memory {
            host.memory = host.load_memory(path);
        }
        host
    }

    /// Reads the memory file into the engine. Returns `None` when the file must not be
    /// written by this process.
    fn load_memory(&mut self, path: PathBuf) -> Option<MemoryFile> {
        let seen = stamp(&path);
        let bad = match fs::read(&path) {
            Ok(bytes) => match import_file(&mut *self.convert.inner, &bytes) {
                None => {
                    return Some(MemoryFile {
                        path,
                        saved: Some(self.convert.export_memory()),
                        seen,
                        unsynced: None,
                    });
                }
                Some(bad) => bad,
            },
            // No file, or no directory for it: nothing learned yet.
            Err(e) if is_missing(&e) => {
                return Some(MemoryFile {
                    path,
                    saved: Some(String::new()),
                    seen,
                    unsynced: None,
                });
            }
            Err(e) => e.to_string(),
        };
        match keep_aside(&path) {
            Ok(aside) => {
                self.memory_error = format!(
                    "{}: {bad}; moved it to {} and kept what could be read",
                    path.display(),
                    aside.display()
                );
                Some(MemoryFile {
                    path,
                    saved: None,
                    seen: None,
                    unsynced: None,
                })
            }
            Err(e) => {
                self.memory_error = format!(
                    "{}: {bad}, and it could not be moved aside ({e}); \
                     picks are kept until fcitx5 stops and the file is left as it is",
                    path.display()
                );
                None
            }
        }
    }

    /// Why the lexicon could not be loaded; empty when it loaded or the toy engine is used.
    pub fn lexicon_error(&self) -> &str {
        &self.lexicon_error
    }

    /// The lexicon that was loaded, its word count and its load time; empty when none was.
    pub fn lexicon_info(&self) -> &str {
        &self.lexicon_info
    }

    /// Why the memory file could not be used as it was; empty when it could.
    pub fn memory_error(&self) -> &str {
        &self.memory_error
    }

    /// What the last save had to do besides writing, once: a file another process left
    /// that this one could not fully read was moved aside first. `None` after it was taken.
    pub fn take_save_notice(&mut self) -> Option<String> {
        self.save_notice.take()
    }

    /// True when every save so far reached the disk: nothing was written since the last
    /// [`Host::save_memory_and_sync`].
    pub fn is_synced(&self) -> bool {
        self.memory
            .as_ref()
            .is_none_or(|memory| memory.unsynced.is_none())
    }

    /// The engine, for a session to use.
    pub fn engine(&mut self) -> &mut dyn Convert {
        &mut self.convert
    }

    /// Writes the engine's memory to the memory file if the engine learned something since
    /// it was loaded or last saved. Returns whether the file was written.
    ///
    /// The file is replaced atomically, without waiting for the disk: the text goes to a
    /// temporary file beside it, which is then renamed over it. A symlink is followed and its
    /// target replaced; the file keeps its permissions, and a new file is private to the
    /// user. If another process wrote the file since this one read it, its picks are kept:
    /// the file is read again and this process's picks since then are applied on top.
    pub fn save_memory(&mut self) -> io::Result<bool> {
        self.save(false)
    }

    /// [`Host::save_memory`], then waits until the file is on disk. For the last save.
    pub fn save_memory_and_sync(&mut self) -> io::Result<bool> {
        self.save(true)
    }

    fn save(&mut self, sync: bool) -> io::Result<bool> {
        let Some(memory) = &mut self.memory else {
            return Ok(false);
        };
        if !self.convert.changed && memory.saved.is_some() {
            return memory.sync_if(sync).map(|()| false);
        }
        let mut text = self.convert.export_memory();
        if memory.saved.as_ref() == Some(&text) {
            self.convert.changed = false;
            self.convert.since_save.clear();
            return memory.sync_if(sync).map(|()| false);
        }
        let now = stamp(&memory.path);
        if now.is_some() && now != memory.seen {
            // Another process wrote the file. Take its memory, then this process's picks. A
            // file it cannot fully read is kept aside first, as at load.
            let learning = &mut self.convert;
            let bad = match fs::read(&memory.path) {
                Ok(bytes) => import_file(&mut *learning.inner, &bytes),
                Err(e) if is_missing(&e) => None,
                Err(e) => Some(e.to_string()),
            };
            for (latin, left, picked, over) in &learning.since_save {
                learning.inner.learn(latin, left, picked, over.as_ref());
            }
            text = learning.inner.export_memory();
            if let Some(bad) = bad {
                let path = memory.path.display();
                match keep_aside(&memory.path) {
                    Ok(aside) => {
                        self.save_notice = Some(format!(
                            "{path}: another process left it and {bad}; moved it to {} \
                             and kept what could be read",
                            aside.display()
                        ));
                    }
                    Err(e) => {
                        return Err(io::Error::new(
                            e.kind(),
                            format!(
                                "{path}: another process left it and {bad}, and it could not \
                                 be moved aside ({e}); not written"
                            ),
                        ));
                    }
                }
            }
        }
        let target = write_atomically(&memory.path, text.as_bytes(), sync)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", memory.path.display())))?;
        memory.saved = Some(text);
        memory.seen = stamp(&target);
        memory.unsynced = (!sync).then_some(target);
        self.convert.changed = false;
        self.convert.since_save.clear();
        Ok(true)
    }
}

impl MemoryFile {
    /// With `sync`, waits until a file an earlier save wrote is on disk.
    fn sync_if(&mut self, sync: bool) -> io::Result<()> {
        if !sync {
            return Ok(());
        }
        if let Some(file) = &self.unsynced {
            sync_file(file)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", file.display())))?;
            self.unsynced = None;
        }
        Ok(())
    }
}

/// True for an error that means the file is not there: nothing was learned yet.
fn is_missing(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Imports a memory file's bytes into `engine`. Returns why the file cannot be kept as it
/// is: it is not UTF-8 (its text lines are still imported), or the engine dropped lines.
fn import_file(engine: &mut dyn Convert, bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    engine.import_memory(&text);
    if std::str::from_utf8(bytes).is_err() {
        return Some("it is not UTF-8 text".to_string());
    }
    let lines = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).count();
    let (had, kept) = (lines(&text), lines(&engine.export_memory()));
    (kept != had).then(|| format!("{} of its {had} lines could not be read", had - kept))
}

/// Waits until `path` and its directory entry are on disk.
fn sync_file(path: &Path) -> io::Result<()> {
    fs::File::open(path)?.sync_all()?;
    if let Some(dir) = path.parent() {
        fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// Where `path` leads when it is a symlink, followed to the end even if the last target
/// does not exist; `path` itself when it is not a link.
fn resolve_link(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    for _ in 0..40 {
        let Ok(next) = fs::read_link(&at) else {
            return at;
        };
        at = match at.parent() {
            Some(dir) if next.is_relative() => dir.join(next),
            _ => next,
        };
    }
    at
}

/// Loads the lexicon, and says which file it was, how many words it holds and how long the
/// load took.
fn load_lexicon(
    named: Option<&Path>,
    data_home: Option<&Path>,
    env: &Env,
) -> Result<(Engine, String), String> {
    let path = find_lexicon(named, data_home, env)?;
    let started = Instant::now();
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let engine = Engine::new(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let info = format!(
        "{}: {} words, loaded in {} ms",
        path.display(),
        engine.lexicon().len(),
        started.elapsed().as_millis()
    );
    Ok((engine, info))
}

/// Moves a memory file that cannot be used to `<name>.unreadable-<n>` beside it, with the
/// first `n` not taken, and returns where it went. Never replaces a file. A symlink stays:
/// the file it leads to is moved, beside that file.
fn keep_aside(path: &Path) -> io::Result<PathBuf> {
    let path = &resolve_link(path);
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("the memory file has no name"))?;
    for n in 1..=1000 {
        let mut aside_name = name.to_os_string();
        aside_name.push(format!(".unreadable-{n}"));
        let aside = path.with_file_name(aside_name);
        if fs::symlink_metadata(&aside).is_ok() {
            continue;
        }
        // A hard link cannot replace a file; where links are refused, rename what is
        // known not to exist.
        match fs::hard_link(path, &aside) {
            Ok(()) => fs::remove_file(path)?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => fs::rename(path, &aside)?,
        }
        return Ok(aside);
    }
    Err(io::Error::other("too many files already moved aside"))
}

/// Replaces the file at `path` with `bytes` so a reader sees either the old file or the new
/// one whole, and returns the path of the file written. A symlink is followed, so the file
/// it leads to is replaced (or made, when the link dangles) and the link stays; where the
/// target's directory cannot be written, the link itself is replaced. With `sync`, waits
/// until the data is on disk.
fn write_atomically(path: &Path, bytes: &[u8], sync: bool) -> io::Result<PathBuf> {
    let target = resolve_link(path);
    if target != path {
        match replace_file(&target, bytes, sync) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {}
            Err(e) => return Err(e),
        }
    }
    replace_file(path, bytes, sync)?;
    Ok(path.to_path_buf())
}

/// Writes `bytes` to a temporary file beside `path` and renames it over `path`. The new
/// file gets the old one's permissions, or is readable by the user only when there was none.
fn replace_file(path: &Path, bytes: &[u8], sync: bool) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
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
    let _ = fs::remove_file(&temp);
    let permissions = fs::metadata(path).ok().map(|meta| meta.permissions());
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(bytes)?;
        if sync {
            file.sync_all()?;
        }
        fs::rename(&temp, path)?;
        if sync {
            fs::File::open(dir)?.sync_all()?;
        }
        Ok(())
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
