//! The C ABI driven from Rust exactly as the addon drives it: the toy engine, the
//! lexicon-cannot-load path, null pointers and a session disabled by a panic.

use std::ffi::CString;
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::session::Key;
use kunchai_ffi::host::Host;
use kunchai_ffi::*;

const CHAR: u32 = 0;
const SPACE: u32 = 1;
const ESCAPE: u32 = 5;
const UP: u32 = 8;
const DOWN: u32 = 9;

/// A fresh directory for one test: under `$KUNCHAI_TEST_TMP` when set, else under cargo's
/// per-target temporary directory.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("KUNCHAI_TEST_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let dir = base.join(format!("ffi-{name}-{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clear the scratch directory");
    }
    fs::create_dir_all(&dir).expect("make the scratch directory");
    dir
}

fn c_path(path: &std::path::Path) -> CString {
    CString::new(path.to_str().expect("UTF-8 path")).expect("no NUL in path")
}

fn text(s: KunchaiStr) -> String {
    if s.len == 0 {
        assert!(s.ptr.is_null(), "an empty string has a null pointer");
        return String::new();
    }
    // SAFETY: the library promises ptr/len name UTF-8 owned by a live object, valid until
    // the next call that changes it; it is copied out at once.
    let bytes = unsafe { std::slice::from_raw_parts(s.ptr, s.len) };
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

/// Everything the addon reads after a key.
#[derive(Debug, PartialEq)]
struct Shown {
    composing: bool,
    preedit: String,
    rows: Vec<(String, bool)>,
    highlight: usize,
    prev: bool,
    next: bool,
    choosing: bool,
}

fn shown(session: *const KunchaiSession) -> Shown {
    // SAFETY: `session` is null or a live session from kunchai_session_new.
    unsafe {
        Shown {
            composing: kunchai_session_is_composing(session),
            preedit: text(kunchai_session_preedit(session)),
            rows: (0..kunchai_session_row_count(session))
                .map(|i| {
                    (
                        text(kunchai_session_row_text(session, i)),
                        kunchai_session_row_is_raw(session, i),
                    )
                })
                .collect(),
            highlight: kunchai_session_highlight(session),
            prev: kunchai_session_has_prev_page(session),
            next: kunchai_session_has_next_page(session),
            choosing: kunchai_session_is_choosing(session),
        }
    }
}

fn nothing_shown() -> Shown {
    Shown {
        composing: false,
        preedit: String::new(),
        rows: vec![],
        highlight: 0,
        prev: false,
        next: false,
        choosing: false,
    }
}

/// Types `latin` letter by letter; every letter must be consumed with nothing committed.
fn type_latin(session: *mut KunchaiSession, engine: *mut KunchaiEngine, latin: &str) {
    for c in latin.chars() {
        // SAFETY: both pointers are live objects made by this test.
        unsafe {
            assert!(kunchai_session_key(session, engine, CHAR, c as u32), "{c}");
            assert_eq!(text(kunchai_session_commit(session)), "");
        }
    }
}

#[test]
fn the_toy_engine_through_the_c_abi() {
    let dir = scratch("toy");
    let data = c_path(&dir);
    // SAFETY: every pointer passed is a live object made here or null; strings are copied
    // out before the next call.
    unsafe {
        let engine = kunchai_engine_new_toy(data.as_ptr());
        assert!(!engine.is_null());
        assert_eq!(text(kunchai_engine_lexicon_error(engine)), "");
        let session = kunchai_session_new();
        assert!(!session.is_null());
        assert_eq!(shown(session), nothing_shown());

        type_latin(session, engine, "kon");
        assert_eq!(
            shown(session),
            Shown {
                composing: true,
                preedit: "kon".into(),
                rows: vec![
                    ("คน".into(), false),
                    ("ก้น".into(), false),
                    ("ค้น".into(), false),
                    ("kon".into(), true),
                ],
                highlight: 0,
                prev: false,
                next: false,
                choosing: false,
            }
        );

        assert!(kunchai_session_key(session, engine, DOWN, 0));
        assert_eq!(kunchai_session_highlight(session), 1);
        assert!(kunchai_session_is_choosing(session));
        assert!(kunchai_session_key(session, engine, SPACE, 0));
        assert_eq!(text(kunchai_session_commit(session)), "ก้น");
        assert_eq!(shown(session), nothing_shown());

        // Not composing: Space passes through.
        assert!(!kunchai_session_key(session, engine, SPACE, 0));
        assert_eq!(text(kunchai_session_commit(session)), "");

        // Punctuation commits the row and itself as one string, and is consumed.
        type_latin(session, engine, "kon");
        assert!(kunchai_session_key(session, engine, CHAR, ',' as u32));
        assert_eq!(text(kunchai_session_commit(session)), "คน,");

        // A click commits a row of the page.
        type_latin(session, engine, "kraikin");
        assert!(kunchai_session_select(session, engine, 1));
        assert_eq!(text(kunchai_session_commit(session)), "ใคร");
        assert_eq!(text(kunchai_session_preedit(session)), "kin");
        assert!(!kunchai_session_select(session, engine, 5));
        assert_eq!(text(kunchai_session_commit(session)), "");

        kunchai_session_reset(session);
        assert_eq!(shown(session), nothing_shown());

        // The toy engine remembers nothing, so no memory file is written.
        assert!(kunchai_engine_save_memory(engine));
        assert!(!dir.join("kunchai/memory.tsv").exists());

        kunchai_session_free(session);
        kunchai_engine_free(engine);
    }
}

#[test]
fn a_lexicon_that_cannot_be_loaded_leaves_only_the_raw_latin() {
    let dir = scratch("nolexicon");
    let data = c_path(&dir);
    let missing = dir.join("missing.bin");
    let damaged = dir.join("damaged.bin");
    fs::write(&damaged, b"not a lexicon").expect("write the damaged file");
    for path in [missing, damaged] {
        let lexicon = c_path(&path);
        // SAFETY: pointers are live objects made here; strings are copied out at once.
        unsafe {
            let engine = kunchai_engine_new(lexicon.as_ptr(), data.as_ptr());
            assert!(!engine.is_null());
            let why = text(kunchai_engine_lexicon_error(engine));
            assert!(
                why.contains(path.to_str().unwrap()),
                "the load error names the file: {why}"
            );
            let session = kunchai_session_new();
            type_latin(session, engine, "kon");
            assert_eq!(shown(session).rows, [("kon".to_string(), true)]);
            assert!(kunchai_session_key(session, engine, SPACE, 0));
            assert_eq!(text(kunchai_session_commit(session)), "kon");
            kunchai_session_free(session);
            kunchai_engine_free(engine);
        }
    }
}

#[test]
fn null_pointers_are_refused_quietly() {
    // SAFETY: null is allowed for every pointer argument.
    unsafe {
        let session = kunchai_session_new();
        let engine = kunchai_engine_new_toy(null());

        assert!(!kunchai_session_key(null_mut(), engine, CHAR, 'k' as u32));
        assert!(!kunchai_session_key(session, null_mut(), CHAR, 'k' as u32));
        assert!(!kunchai_session_select(null_mut(), engine, 0));
        assert!(!kunchai_session_select(session, null_mut(), 0));
        assert_eq!(shown(session), nothing_shown());

        kunchai_session_reset(null_mut());
        assert!(!kunchai_session_is_dead(null()));
        assert_eq!(text(kunchai_session_commit(null())), "");
        assert_eq!(shown(null()), nothing_shown());
        assert_eq!(text(kunchai_session_row_text(null(), 0)), "");
        assert!(!kunchai_session_row_is_raw(null(), 0));
        assert_eq!(text(kunchai_engine_lexicon_error(null())), "");
        assert_eq!(text(kunchai_engine_lexicon_info(null())), "");
        assert_eq!(text(kunchai_engine_memory_error(null())), "");
        assert_eq!(text(kunchai_engine_save_error(null())), "");
        assert!(!kunchai_engine_save_memory(null_mut()));
        kunchai_session_free(null_mut());
        kunchai_engine_free(null_mut());

        // A row past the page reads as empty.
        type_latin(session, engine, "kon");
        assert_eq!(text(kunchai_session_row_text(session, 4)), "");
        assert!(!kunchai_session_row_is_raw(session, 99));

        kunchai_session_free(session);
        kunchai_engine_free(engine);
    }
}

/// Panics on the second conversion.
struct PanicsLater {
    calls: std::cell::Cell<u32>,
}

impl Convert for PanicsLater {
    fn convert(&self, _latin: &str, _left: &LeftContext) -> Conversion {
        self.calls.set(self.calls.get() + 1);
        assert!(self.calls.get() < 2, "deliberate panic in a test engine");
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

#[test]
fn a_panic_disables_that_session_only() {
    let panicky = engine_from_host(Host::with_engine(
        Box::new(PanicsLater {
            calls: std::cell::Cell::new(0),
        }),
        None,
    ));
    // SAFETY: pointers are live objects made here.
    unsafe {
        let toy = kunchai_engine_new_toy(null());
        let session = kunchai_session_new();
        let other = kunchai_session_new();

        assert!(kunchai_session_key(session, panicky, CHAR, 'k' as u32));
        assert_eq!(text(kunchai_session_preedit(session)), "k");
        assert!(!kunchai_session_is_dead(session));
        // Choosing when it dies: a dead session numbers no rows.
        assert!(kunchai_session_key(session, panicky, DOWN, 0));
        assert!(kunchai_session_is_choosing(session));

        assert!(!kunchai_session_key(session, panicky, CHAR, 'o' as u32));
        assert!(kunchai_session_is_dead(session));
        assert_eq!(shown(session), nothing_shown());

        // Dead stays dead, even with a sound engine: every key reaches the application.
        for (key, codepoint) in [(CHAR, 'k' as u32), (SPACE, 0), (ESCAPE, 0)] {
            assert!(!kunchai_session_key(session, toy, key, codepoint));
            assert_eq!(text(kunchai_session_commit(session)), "");
            assert_eq!(shown(session), nothing_shown());
        }
        assert!(!kunchai_session_select(session, toy, 0));
        kunchai_session_reset(session);
        assert!(kunchai_session_is_dead(session));

        // Another session is unaffected.
        type_latin(other, toy, "kon");
        assert!(!kunchai_session_is_dead(other));

        kunchai_session_free(session);
        kunchai_session_free(other);
        kunchai_engine_free(toy);
        kunchai_engine_free(panicky);
    }
}

#[test]
fn the_session_says_when_digits_pick_rows() {
    // SAFETY: pointers are live objects made here or null.
    unsafe {
        let engine = kunchai_engine_new_toy(null());
        let session = kunchai_session_new();
        assert!(!kunchai_session_is_choosing(null()));
        assert!(!kunchai_session_is_choosing(session));

        // Typing, and a tone digit: digits are tones, not rows.
        type_latin(session, engine, "kon");
        assert!(!kunchai_session_is_choosing(session));
        assert!(kunchai_session_key(session, engine, CHAR, '2' as u32));
        assert_eq!(text(kunchai_session_preedit(session)), "kon2");
        assert!(!kunchai_session_is_choosing(session));

        // Moving the highlight, either way, starts choosing; a letter ends it.
        for mover in [DOWN, UP] {
            assert!(kunchai_session_key(session, engine, mover, 0));
            assert!(kunchai_session_is_choosing(session), "{mover}");
        }
        type_latin(session, engine, "g");
        assert!(!kunchai_session_is_choosing(session));
        kunchai_session_reset(session);

        // A pick that leaves letters goes back to typing; so does reset.
        type_latin(session, engine, "kraikin");
        assert!(kunchai_session_key(session, engine, DOWN, 0));
        assert!(kunchai_session_key(session, engine, CHAR, '2' as u32));
        assert_eq!(text(kunchai_session_commit(session)), "ใคร");
        assert_eq!(text(kunchai_session_preedit(session)), "kin");
        assert!(!kunchai_session_is_choosing(session));
        assert!(kunchai_session_key(session, engine, DOWN, 0));
        assert!(kunchai_session_is_choosing(session));
        kunchai_session_reset(session);
        assert!(!kunchai_session_is_choosing(session));

        kunchai_session_free(session);
        kunchai_engine_free(engine);
    }
}

#[test]
fn key_codes_map_to_session_keys() {
    assert_eq!(key_from_code(CHAR, 'k' as u32), Key::Char('k'));
    assert_eq!(key_from_code(CHAR, 0xD800), Key::Other);
    assert_eq!(key_from_code(3, 0), Key::ShiftEnter);
    assert_eq!(key_from_code(16, 0), Key::PageDown);
    assert_eq!(key_from_code(17, 0), Key::Chord);
    assert_eq!(key_from_code(18, 0), Key::Other);
    assert_eq!(key_from_code(999, 0), Key::Other);
}
