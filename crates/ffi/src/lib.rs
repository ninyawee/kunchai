//! C ABI over kunchai-core, for the fcitx5 addon and the Android shell. See docs/spec.md,
//! "fcitx5 addon" and "Android shell", and the header `include/kunchai.h`, which is written by
//! hand and must match this file.
//!
//! Two kinds of object cross the boundary: an engine (`KunchaiEngine`), one per addon and
//! shared by every text field, and a session (`KunchaiSession`), one per text field. Every
//! entry point accepts null pointers (it then does nothing and returns false, zero or an
//! empty string) and runs inside `catch_unwind`, so a panic never unwinds into C. A panic in a
//! session call marks that session dead: from then on it composes nothing and consumes no key.
//!
//! Strings handed back point into the object they were read from and stay valid until the
//! next call that changes that object, or its free.

pub mod host;

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::session::{Key, Session, View};

use host::{EngineKind, Env, Host, Options};

/// Bumped whenever a signature or a constant of `include/kunchai.h` changes.
pub const KUNCHAI_ABI_VERSION: u32 = 4;

/// The key codes of `kunchai_session_key`, as named in the header.
pub const KEY_CODES: &[(&str, u32)] = &[
    ("KUNCHAI_KEY_CHAR", 0),
    ("KUNCHAI_KEY_SPACE", 1),
    ("KUNCHAI_KEY_ENTER", 2),
    ("KUNCHAI_KEY_SHIFT_ENTER", 3),
    ("KUNCHAI_KEY_BACKSPACE", 4),
    ("KUNCHAI_KEY_ESCAPE", 5),
    ("KUNCHAI_KEY_TAB", 6),
    ("KUNCHAI_KEY_SHIFT_TAB", 7),
    ("KUNCHAI_KEY_UP", 8),
    ("KUNCHAI_KEY_DOWN", 9),
    ("KUNCHAI_KEY_LEFT", 10),
    ("KUNCHAI_KEY_RIGHT", 11),
    ("KUNCHAI_KEY_HOME", 12),
    ("KUNCHAI_KEY_END", 13),
    ("KUNCHAI_KEY_DELETE", 14),
    ("KUNCHAI_KEY_PAGE_UP", 15),
    ("KUNCHAI_KEY_PAGE_DOWN", 16),
    ("KUNCHAI_KEY_CHORD", 17),
    ("KUNCHAI_KEY_OTHER", 18),
];

/// The session key for a key code and, for `KUNCHAI_KEY_CHAR`, its Unicode scalar value.
/// Unknown codes and invalid characters become [`Key::Other`].
pub fn key_from_code(code: u32, codepoint: u32) -> Key {
    match code {
        0 => char::from_u32(codepoint).map_or(Key::Other, Key::Char),
        1 => Key::Space,
        2 => Key::Enter,
        3 => Key::ShiftEnter,
        4 => Key::Backspace,
        5 => Key::Escape,
        6 => Key::Tab,
        7 => Key::ShiftTab,
        8 => Key::Up,
        9 => Key::Down,
        10 => Key::Left,
        11 => Key::Right,
        12 => Key::Home,
        13 => Key::End,
        14 => Key::Delete,
        15 => Key::PageUp,
        16 => Key::PageDown,
        17 => Key::Chord,
        _ => Key::Other,
    }
}

/// UTF-8 text owned by the object it came from; not NUL-terminated. `ptr` is null when `len`
/// is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct KunchaiStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl KunchaiStr {
    const EMPTY: KunchaiStr = KunchaiStr {
        ptr: std::ptr::null(),
        len: 0,
    };

    fn of(text: &str) -> KunchaiStr {
        if text.is_empty() {
            KunchaiStr::EMPTY
        } else {
            KunchaiStr {
                ptr: text.as_ptr(),
                len: text.len(),
            }
        }
    }
}

/// The engine object: a [`Host`] and what to report of the last memory save.
pub struct KunchaiEngine {
    host: Host,
    /// Why the last save failed, when that has not been reported before; else empty.
    save_error: String,
    /// The failure reported last, until a save succeeds. A failure that repeats it is not
    /// reported again, so the log gets one line, not one per focus change.
    reported: String,
}

impl KunchaiEngine {
    fn boxed(host: Host) -> *mut KunchaiEngine {
        Box::into_raw(Box::new(KunchaiEngine {
            host,
            save_error: String::new(),
            reported: String::new(),
        }))
    }
}

/// The session object: a [`Session`] and the result of its last call, kept so the C side can
/// read it through pointers.
pub struct KunchaiSession {
    session: Session,
    view: View,
    commit: String,
    dead: bool,
    /// Whether this session's picks teach the engine; see `kunchai_session_set_learning`.
    learning: bool,
}

/// An engine seen through a session that must not teach it: it converts as the engine does and
/// forgets every pick.
struct NoLearning<'a>(&'a mut dyn Convert);

impl Convert for NoLearning<'_> {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        self.0.convert(latin, left)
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

impl KunchaiSession {
    fn new() -> KunchaiSession {
        KunchaiSession {
            session: Session::new(),
            view: View::default(),
            commit: String::new(),
            dead: false,
            learning: true,
        }
    }

    /// Runs `change` with the engine, or with the engine behind [`NoLearning`] when this
    /// session does not learn, as [`KunchaiSession::update`] does.
    fn update_with<T>(
        &mut self,
        engine: &mut KunchaiEngine,
        fallback: T,
        change: impl FnOnce(&mut Session, &mut dyn Convert) -> (T, Option<String>),
    ) -> T {
        let learning = self.learning;
        self.update(fallback, |s| {
            let engine = engine.host.engine();
            if learning {
                change(s, engine)
            } else {
                change(s, &mut NoLearning(engine))
            }
        })
    }

    /// Runs `change` on the session and caches the resulting view and commit. A panic marks
    /// the session dead and clears what it shows. Returns `change`'s result, or `fallback` on
    /// a dead session or a panic.
    fn update<T>(
        &mut self,
        fallback: T,
        change: impl FnOnce(&mut Session) -> (T, Option<String>),
    ) -> T {
        self.commit.clear();
        if self.dead {
            return fallback;
        }
        let session = &mut self.session;
        let ran = catch_unwind(AssertUnwindSafe(|| {
            let (result, commit) = change(session);
            (result, commit, session.view())
        }));
        match ran {
            Ok((result, commit, view)) => {
                self.commit = commit.unwrap_or_default();
                self.view = view;
                result
            }
            Err(_) => {
                self.dead = true;
                self.view = View::default();
                fallback
            }
        }
    }
}

/// Runs `f`, turning a panic into `fallback`.
fn guarded<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// A path argument: `None` for null, an empty string or text that is not UTF-8.
///
/// # Safety
/// `path` is null or points to a NUL-terminated string that stays valid during the call.
unsafe fn path_arg(path: *const c_char) -> Option<PathBuf> {
    if path.is_null() {
        return None;
    }
    // SAFETY: not null, and the caller promises a NUL-terminated string valid for this call.
    let text = unsafe { CStr::from_ptr(path) }.to_str().ok()?;
    (!text.is_empty()).then(|| PathBuf::from(text))
}

fn engine_new(
    kind: EngineKind,
    lexicon: Option<PathBuf>,
    data_home: Option<PathBuf>,
) -> *mut KunchaiEngine {
    guarded(std::ptr::null_mut(), || {
        let options = Options {
            kind,
            lexicon,
            data_home,
        };
        let host = Host::open(&options, &Env::from_process());
        KunchaiEngine::boxed(host)
    })
}

/// See `include/kunchai.h`.
#[unsafe(no_mangle)]
pub extern "C" fn kunchai_abi_version() -> u32 {
    KUNCHAI_ABI_VERSION
}

/// See `include/kunchai.h`.
///
/// # Safety
/// Each argument is null or a NUL-terminated string valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_new(
    lexicon_path: *const c_char,
    data_dir: *const c_char,
) -> *mut KunchaiEngine {
    // SAFETY: forwarded from this function's own contract.
    let (lexicon, data_home) = unsafe { (path_arg(lexicon_path), path_arg(data_dir)) };
    engine_new(EngineKind::Lexicon, lexicon, data_home)
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `data_dir` is null or a NUL-terminated string valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_new_toy(data_dir: *const c_char) -> *mut KunchaiEngine {
    // SAFETY: forwarded from this function's own contract.
    let data_home = unsafe { path_arg(data_dir) };
    engine_new(EngineKind::Toy, None, data_home)
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live pointer from `kunchai_engine_new*`, not used again afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_free(engine: *mut KunchaiEngine) {
    if engine.is_null() {
        return;
    }
    // SAFETY: not null, made by Box::into_raw in engine_new, and the caller gives up the
    // pointer here, so this is the one owner.
    let mut engine = unsafe { Box::from_raw(engine) };
    guarded((), || {
        let _ = engine.host.save_memory_and_sync();
        drop(engine);
    });
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_lexicon_error(engine: *const KunchaiEngine) -> KunchaiStr {
    // SAFETY: null or live per the contract; only read.
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return KunchaiStr::EMPTY;
    };
    guarded(KunchaiStr::EMPTY, || {
        KunchaiStr::of(engine.host.lexicon_error())
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_lexicon_info(engine: *const KunchaiEngine) -> KunchaiStr {
    // SAFETY: null or live per the contract; only read.
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return KunchaiStr::EMPTY;
    };
    guarded(KunchaiStr::EMPTY, || {
        KunchaiStr::of(engine.host.lexicon_info())
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_memory_error(engine: *const KunchaiEngine) -> KunchaiStr {
    // SAFETY: null or live per the contract; only read.
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return KunchaiStr::EMPTY;
    };
    guarded(KunchaiStr::EMPTY, || {
        KunchaiStr::of(engine.host.memory_error())
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live engine pointer not in use by another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_save_memory(engine: *mut KunchaiEngine) -> bool {
    // SAFETY: null or live per the contract, and no other reference to it exists during
    // this call.
    let Some(engine) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    guarded(false, || match engine.host.save_memory() {
        Ok(_) => {
            engine.reported.clear();
            match engine.host.take_save_notice() {
                // Saved, but a file another process left had to be moved aside first: report
                // it the way a failure is reported, once.
                Some(notice) => {
                    engine.save_error = notice;
                    false
                }
                None => {
                    engine.save_error.clear();
                    true
                }
            }
        }
        Err(e) => {
            let why = e.to_string();
            if why == engine.reported {
                engine.save_error.clear();
            } else {
                engine.save_error.clone_from(&why);
                engine.reported = why;
            }
            false
        }
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `engine` is null or a live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_engine_save_error(engine: *const KunchaiEngine) -> KunchaiStr {
    // SAFETY: null or live per the contract; only read.
    let Some(engine) = (unsafe { engine.as_ref() }) else {
        return KunchaiStr::EMPTY;
    };
    KunchaiStr::of(&engine.save_error)
}

/// See `include/kunchai.h`.
#[unsafe(no_mangle)]
pub extern "C" fn kunchai_session_new() -> *mut KunchaiSession {
    guarded(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(KunchaiSession::new()))
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or a live pointer from `kunchai_session_new`, not used again afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_free(session: *mut KunchaiSession) {
    if session.is_null() {
        return;
    }
    // SAFETY: not null, made by Box::into_raw in kunchai_session_new, and the caller gives up
    // the pointer here, so this is the one owner.
    let session = unsafe { Box::from_raw(session) };
    guarded((), || drop(session));
}

/// Borrows a session and an engine for one mutating call.
///
/// # Safety
/// Each pointer is null or live, and neither is in use by another call.
unsafe fn borrow_both<'a>(
    session: *mut KunchaiSession,
    engine: *mut KunchaiEngine,
) -> Option<(&'a mut KunchaiSession, &'a mut KunchaiEngine)> {
    // SAFETY: null or live per the contract; they are different objects of different types,
    // so the two exclusive references do not alias.
    unsafe { Some((session.as_mut()?, engine.as_mut()?)) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` and `engine` are each null or live, and neither is in use by another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_key(
    session: *mut KunchaiSession,
    engine: *mut KunchaiEngine,
    key: u32,
    codepoint: u32,
) -> bool {
    // SAFETY: forwarded from this function's own contract.
    let Some((session, engine)) = (unsafe { borrow_both(session, engine) }) else {
        return false;
    };
    let key = key_from_code(key, codepoint);
    session.update_with(engine, false, |s, engine| {
        let result = s.handle_key(key, engine);
        (result.consumed, result.commit)
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` and `engine` are each null or live, and neither is in use by another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_select(
    session: *mut KunchaiSession,
    engine: *mut KunchaiEngine,
    row: usize,
) -> bool {
    // SAFETY: forwarded from this function's own contract.
    let Some((session, engine)) = (unsafe { borrow_both(session, engine) }) else {
        return false;
    };
    session.update_with(engine, false, |s, engine| {
        let commit = s.select(row, engine);
        (commit.is_some(), commit)
    })
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live and not in use by another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_set_learning(
    session: *mut KunchaiSession,
    learning: bool,
) {
    // SAFETY: null or live per the contract, with no other reference during this call.
    if let Some(session) = unsafe { session.as_mut() } {
        session.learning = learning;
    }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live and not in use by another call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_reset(session: *mut KunchaiSession) {
    // SAFETY: null or live per the contract, with no other reference during this call.
    let Some(session) = (unsafe { session.as_mut() }) else {
        return;
    };
    session.update((), |s| {
        s.reset();
        ((), None)
    });
}

/// Reads from a session, giving `fallback` for null.
///
/// # Safety
/// `session` is null or live.
unsafe fn read<T>(
    session: *const KunchaiSession,
    fallback: T,
    f: impl FnOnce(&KunchaiSession) -> T,
) -> T {
    // SAFETY: null or live per the contract; only read.
    match unsafe { session.as_ref() } {
        Some(session) => guarded(fallback, || f(session)),
        None => fallback,
    }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_is_dead(session: *const KunchaiSession) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, false, |s| s.dead) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_commit(session: *const KunchaiSession) -> KunchaiStr {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, KunchaiStr::EMPTY, |s| KunchaiStr::of(&s.commit)) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_is_composing(session: *const KunchaiSession) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, false, |s| !s.view.preedit.is_empty()) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_preedit(session: *const KunchaiSession) -> KunchaiStr {
    // SAFETY: forwarded from this function's own contract.
    unsafe {
        read(session, KunchaiStr::EMPTY, |s| {
            KunchaiStr::of(&s.view.preedit)
        })
    }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_row_count(session: *const KunchaiSession) -> usize {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, 0, |s| s.view.rows.len()) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_row_text(
    session: *const KunchaiSession,
    row: usize,
) -> KunchaiStr {
    // SAFETY: forwarded from this function's own contract.
    unsafe {
        read(session, KunchaiStr::EMPTY, |s| {
            s.view
                .rows
                .get(row)
                .map_or(KunchaiStr::EMPTY, |r| KunchaiStr::of(&r.text))
        })
    }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_row_is_raw(
    session: *const KunchaiSession,
    row: usize,
) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe {
        read(session, false, |s| {
            s.view.rows.get(row).is_some_and(|r| r.raw)
        })
    }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_highlight(session: *const KunchaiSession) -> usize {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, 0, |s| s.view.highlight) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_has_prev_page(session: *const KunchaiSession) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, false, |s| s.view.has_prev_page) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_has_next_page(session: *const KunchaiSession) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, false, |s| s.view.has_next_page) }
}

/// See `include/kunchai.h`.
///
/// # Safety
/// `session` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kunchai_session_is_choosing(session: *const KunchaiSession) -> bool {
    // SAFETY: forwarded from this function's own contract.
    unsafe { read(session, false, |s| s.view.choosing) }
}

/// Wraps an engine built in Rust as an engine object, for tests that need an engine with
/// behaviour of their own (memory, panics). Free it with `kunchai_engine_free`.
pub fn engine_from_host(host: Host) -> *mut KunchaiEngine {
    KunchaiEngine::boxed(host)
}
