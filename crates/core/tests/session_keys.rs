//! The session against docs/spec.md, "Session": every row of both key tables, the candidate
//! arrangement, paging, partial commits and the left context.

use std::cell::RefCell;

use kunchai_core::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use kunchai_core::session::{Key, KeyResult, PAGE_SIZE, Row, Session, View};
use kunchai_core::toy::ToyEngine;

/// One call to `learn`: the buffer, the picked text and the text of the first row.
type Learned = (String, String, Option<String>);

/// Wraps an engine and records every call the session makes to it.
struct Recorder<E> {
    inner: E,
    converts: RefCell<Vec<(String, LeftContext)>>,
    learned: Vec<Learned>,
}

impl<E: Convert> Recorder<E> {
    fn new(inner: E) -> Self {
        Recorder {
            inner,
            converts: RefCell::new(Vec::new()),
            learned: Vec::new(),
        }
    }

    fn last_convert(&self) -> (String, LeftContext) {
        self.converts
            .borrow()
            .last()
            .cloned()
            .expect("the session converted at least once")
    }
}

impl<E: Convert> Convert for Recorder<E> {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        self.converts
            .borrow_mut()
            .push((latin.to_string(), left.clone()));
        self.inner.convert(latin, left)
    }

    fn learn(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        over: Option<&Candidate>,
    ) {
        for word in &picked.words {
            assert!(
                latin.get(word.latin.clone()).is_some(),
                "word {:?} at {:?} lies outside the buffer {latin:?}",
                word.text,
                word.latin
            );
        }
        self.learned.push((
            latin.to_string(),
            picked.text.clone(),
            over.map(|over| over.text.clone()),
        ));
        self.inner.learn(latin, left, picked, over);
    }
}

/// Offers the same readings for any buffer: `full` texts with their word counts, and
/// `prefix` texts with how many bytes of the buffer each uses.
struct Fixed {
    full: Vec<(String, usize)>,
    prefix: Vec<(String, usize)>,
}

impl Fixed {
    fn new(full: &[(&str, usize)], prefix: &[(&str, usize)]) -> Fixed {
        Fixed {
            full: full.iter().map(|(t, n)| (t.to_string(), *n)).collect(),
            prefix: prefix.iter().map(|(t, n)| (t.to_string(), *n)).collect(),
        }
    }

    /// `full` readings named f0, f1, ... of one word each and `prefix` readings p0, p1, ...
    /// each using one byte.
    fn counted(full: usize, prefix: usize) -> Fixed {
        Fixed {
            full: (0..full).map(|i| (format!("f{i}"), 1)).collect(),
            prefix: (0..prefix).map(|i| (format!("p{i}"), 1)).collect(),
        }
    }
}

impl Convert for Fixed {
    fn convert(&self, latin: &str, _left: &LeftContext) -> Conversion {
        let full = self
            .full
            .iter()
            .map(|(text, words)| Candidate {
                text: text.clone(),
                latin_len: latin.len(),
                words: (0..*words)
                    .map(|i| CandidateWord {
                        text: format!("{text}#{i}"),
                        latin: 0..latin.len(),
                    })
                    .collect(),
                cost: 0.0,
            })
            .collect();
        let prefix = self
            .prefix
            .iter()
            .filter(|(_, used)| *used <= latin.len())
            .map(|(text, used)| Candidate {
                text: text.clone(),
                latin_len: *used,
                words: vec![CandidateWord {
                    text: text.clone(),
                    latin: 0..*used,
                }],
                cost: 1.0,
            })
            .collect();
        Conversion {
            full,
            prefix,
            ..Conversion::default()
        }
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

fn type_text(session: &mut Session, engine: &mut dyn Convert, text: &str) {
    for c in text.chars() {
        let result = session.handle_key(Key::Char(c), engine);
        assert_eq!(result, consumed(None), "typing {c:?} of {text:?}");
    }
}

fn consumed(commit: Option<&str>) -> KeyResult {
    KeyResult {
        consumed: true,
        commit: commit.map(str::to_string),
    }
}

fn passed(commit: Option<&str>) -> KeyResult {
    KeyResult {
        consumed: false,
        commit: commit.map(str::to_string),
    }
}

fn learned(latin: &str, picked: &str, over: &str) -> Learned {
    (
        latin.to_string(),
        picked.to_string(),
        Some(over.to_string()),
    )
}

fn texts(view: &View) -> Vec<&str> {
    view.rows.iter().map(|row| row.text.as_str()).collect()
}

fn raw_rows(view: &View) -> Vec<usize> {
    (0..view.rows.len()).filter(|&i| view.rows[i].raw).collect()
}

fn composing(text: &str) -> (Session, Recorder<ToyEngine>) {
    let mut engine = Recorder::new(ToyEngine::new());
    let mut session = Session::new();
    type_text(&mut session, &mut engine, text);
    (session, engine)
}

/// Picks a row of the first page by its digit, as a user does: Down moves the highlight,
/// and from then on a digit commits its row.
fn pick(session: &mut Session, engine: &mut dyn Convert, digit: char) -> KeyResult {
    assert_eq!(session.handle_key(Key::Down, engine), consumed(None));
    session.handle_key(Key::Char(digit), engine)
}

// ---- Keys while composing ------------------------------------------------------------------

#[test]
fn letters_append_in_the_case_typed() {
    let (session, engine) = composing("KoN");
    let view = session.view();
    assert_eq!(view.preedit, "KoN");
    assert_eq!(texts(&view), ["คน", "ก้น", "ค้น", "KoN"]);
    assert_eq!(view.highlight, 0);
    assert_eq!(engine.last_convert().0, "KoN");
}

#[test]
fn letters_past_64_are_swallowed() {
    let mut engine = ToyEngine::new();
    let mut session = Session::new();
    for i in 0..80 {
        let c = if i % 2 == 0 { 'a' } else { 'B' };
        assert_eq!(
            session.handle_key(Key::Char(c), &mut engine),
            consumed(None)
        );
    }
    assert_eq!(session.view().preedit.len(), 64);
    assert_eq!(
        session.handle_key(Key::Char('\''), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view().preedit.len(), 64);
}

#[test]
fn apostrophe_appends_while_composing() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(
        session.handle_key(Key::Char('\''), &mut engine),
        consumed(None)
    );
    type_text(&mut session, &mut engine, "kin");
    assert_eq!(session.view().preedit, "kon'kin");
    assert_eq!(engine.last_convert().0, "kon'kin");
}

#[test]
fn space_commits_the_highlighted_row_without_a_space() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("คน"))
    );
    assert!(!session.is_composing());
    assert_eq!(session.view(), View::default());
    assert!(
        engine.learned.is_empty(),
        "accepting the first row teaches nothing"
    );
}

#[test]
fn enter_commits_the_highlighted_row_without_a_newline() {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    assert_eq!(
        session.handle_key(Key::Enter, &mut engine),
        consumed(Some("ก้น"))
    );
    assert!(!session.is_composing());
    assert_eq!(engine.learned, [learned("kon", "ก้น", "คน")]);
}

#[test]
fn shift_enter_commits_the_latin_and_does_not_learn() {
    let (mut session, mut engine) = composing("Kon");
    assert_eq!(
        session.handle_key(Key::ShiftEnter, &mut engine),
        consumed(Some("Kon"))
    );
    assert!(!session.is_composing());
    assert!(engine.learned.is_empty());
    assert_eq!(session.left_context(), &LeftContext::default());
}

#[test]
fn once_the_highlight_has_moved_digits_commit_that_row_of_the_page() {
    for mover in [
        Key::Down,
        Key::Up,
        Key::Tab,
        Key::ShiftTab,
        Key::PageDown,
        Key::PageUp,
    ] {
        for (digit, expected) in [('1', "คน"), ('2', "ก้น"), ('3', "ค้น"), ('4', "kon")]
        {
            let (mut session, mut engine) = composing("kon");
            assert!(!session.is_choosing());
            assert_eq!(session.handle_key(mover, &mut engine), consumed(None));
            assert!(session.is_choosing(), "{mover:?}");
            assert_eq!(
                session.handle_key(Key::Char(digit), &mut engine),
                consumed(Some(expected)),
                "{mover:?}, then digit {digit}"
            );
            assert!(!session.is_composing());
            assert!(!session.is_choosing());
        }
    }
}

/// The view says the session is choosing exactly when `is_choosing` does, so a host numbers
/// the rows only while the digits pick them.
fn choosing(session: &Session) -> bool {
    let shown = session.view().choosing;
    assert_eq!(shown, session.is_choosing());
    shown
}

#[test]
fn the_view_says_choosing_only_while_digits_pick_rows() {
    let mut engine = Recorder::new(ToyEngine::new());
    let mut session = Session::new();
    assert!(!choosing(&session), "not composing");
    type_text(&mut session, &mut engine, "kon");
    assert!(!choosing(&session), "typing");
    session.handle_key(Key::Char('2'), &mut engine);
    assert_eq!(session.view().preedit, "kon2");
    assert!(!choosing(&session), "a tone digit");
    session.handle_key(Key::Escape, &mut engine);

    // Each key that moves the highlight starts choosing; keys that neither move it nor
    // change the buffer keep it so.
    for mover in [
        Key::Down,
        Key::Up,
        Key::Tab,
        Key::ShiftTab,
        Key::PageDown,
        Key::PageUp,
    ] {
        let (mut session, mut engine) = composing("kon");
        session.handle_key(mover, &mut engine);
        assert!(choosing(&session), "{mover:?}");
        for key in [Key::Left, Key::Right, Key::Home, Key::End, Key::Delete] {
            session.handle_key(key, &mut engine);
            assert!(choosing(&session), "{mover:?}, then {key:?}");
        }
        for key in [Key::Chord, Key::Other] {
            assert_eq!(session.handle_key(key, &mut engine), passed(None));
            assert!(choosing(&session), "{mover:?}, then {key:?}");
        }
        // A digit with no row is swallowed and changes nothing.
        session.handle_key(Key::Char('6'), &mut engine);
        assert!(choosing(&session), "{mover:?}, then 6");
    }

    // Each edit of the buffer goes back to typing, or ends composing.
    let edits: [(Key, &str); 5] = [
        (Key::Char('g'), "kong"),
        (Key::Char('K'), "konK"),
        (Key::Char('\''), "kon'"),
        (Key::Backspace, "ko"),
        (Key::Escape, ""),
    ];
    for (edit, preedit) in edits {
        let (mut session, mut engine) = composing("kon");
        session.handle_key(Key::Down, &mut engine);
        assert!(choosing(&session));
        session.handle_key(edit, &mut engine);
        assert_eq!(session.view().preedit, preedit, "{edit:?}");
        assert!(!choosing(&session), "{edit:?}");
    }
    let (mut session, mut engine) = composing("k");
    session.handle_key(Key::Down, &mut engine);
    session.handle_key(Key::Backspace, &mut engine);
    assert!(!session.is_composing());
    assert!(!choosing(&session), "the only letter deleted");

    // A pick that leaves letters composing goes back to typing: by digit, by Space, by
    // Enter and by a click.
    let picks: [(Key, Option<usize>); 4] = [
        (Key::Char('2'), None),
        (Key::Space, None),
        (Key::Enter, None),
        (Key::Other, Some(1)),
    ];
    for (key, click) in picks {
        let (mut session, mut engine) = composing("kraikin");
        session.handle_key(Key::Down, &mut engine);
        assert!(choosing(&session));
        let committed = match click {
            Some(row) => session.select(row, &mut engine),
            None => session.handle_key(key, &mut engine).commit,
        };
        assert_eq!(committed.as_deref(), Some("ใคร"), "{key:?} {click:?}");
        assert_eq!(session.view().preedit, "kin");
        assert!(!choosing(&session), "{key:?} {click:?}");
        // The rest types tones again.
        session.handle_key(Key::Char('1'), &mut engine);
        assert_eq!(session.view().preedit, "kin1");
    }

    // A pick that ends composing, and reset, which the host calls on focus loss, a client
    // reset and an input method switch.
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    session.handle_key(Key::Char('1'), &mut engine);
    assert!(!session.is_composing());
    assert!(!choosing(&session), "a pick that ends composing");
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    session.reset();
    assert!(!choosing(&session), "reset");
    type_text(&mut session, &mut engine, "kon");
    assert!(!choosing(&session), "typing after reset");
}

#[test]
fn a_digit_with_no_row_is_swallowed_while_choosing() {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    let before = session.view();
    for digit in ['5', '6'] {
        assert_eq!(
            session.handle_key(Key::Char(digit), &mut engine),
            consumed(None)
        );
        assert_eq!(session.view(), before);
        assert!(session.is_choosing());
    }
    assert!(engine.learned.is_empty());
}

#[test]
fn a_digit_from_0_to_4_right_after_a_letter_is_a_tone_while_typing() {
    for digit in ['0', '1', '2', '3', '4'] {
        let (mut session, mut engine) = composing("kon");
        assert_eq!(
            session.handle_key(Key::Char(digit), &mut engine),
            consumed(None),
            "digit {digit}"
        );
        let view = session.view();
        assert_eq!(view.preedit, format!("kon{digit}"));
        // The toy engine reads the digit with its word; the raw row shows it as typed.
        assert_eq!(
            texts(&view),
            ["คน", "ก้น", "ค้น", format!("kon{digit}").as_str()]
        );
        assert_eq!(engine.last_convert().0, format!("kon{digit}"));
        assert!(!session.is_choosing());
        assert!(engine.learned.is_empty());
    }
}

#[test]
fn any_other_digit_while_typing_commits_the_first_row_and_itself() {
    // 5 to 9 are never tones.
    for digit in ['5', '6', '7', '8', '9'] {
        let (mut session, mut engine) = composing("kon");
        assert_eq!(
            session.handle_key(Key::Char(digit), &mut engine),
            consumed(Some(&format!("คน{digit}"))),
            "digit {digit}"
        );
        assert!(!session.is_composing());
        assert_eq!(session.left_context(), &LeftContext::default());
        assert!(engine.learned.is_empty());
    }
    // 0 to 4 are not when the character before is a digit or an apostrophe.
    for (typed, digit, committed) in [("kon2", '2', "คน2"), ("kon'", '1', "คน1")] {
        let (mut session, mut engine) = composing(typed);
        assert_eq!(
            session.handle_key(Key::Char(digit), &mut engine),
            consumed(Some(committed)),
            "{typed} then {digit}"
        );
        assert!(!session.is_composing());
    }
}

#[test]
fn a_digit_does_not_start_a_composition() {
    let mut engine = Recorder::new(ToyEngine::new());
    let mut session = Session::new();
    for digit in ['0', '2', '4', '7'] {
        assert_eq!(
            session.handle_key(Key::Char(digit), &mut engine),
            passed(None)
        );
        assert!(!session.is_composing());
    }
}

#[test]
fn editing_the_buffer_goes_back_to_typing() {
    let edits: [(Key, &str); 4] = [
        (Key::Char('g'), "kong"),
        (Key::Char('\''), "kon'"),
        (Key::Backspace, "ko"),
        (Key::Char('K'), "konK"),
    ];
    for (edit, preedit) in edits {
        let (mut session, mut engine) = composing("kon");
        session.handle_key(Key::Down, &mut engine);
        assert!(session.is_choosing());
        assert_eq!(session.handle_key(edit, &mut engine), consumed(None));
        assert_eq!(session.view().preedit, preedit, "{edit:?}");
        assert_eq!(session.view().highlight, 0);
        assert!(!session.is_choosing(), "{edit:?}");
    }
    // Keys that neither move the highlight nor change the buffer change nothing.
    let (mut session, mut engine) = composing("kon");
    for key in [
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Delete,
        Key::Chord,
        Key::Other,
    ] {
        session.handle_key(key, &mut engine);
        assert!(!session.is_choosing(), "{key:?}");
    }
    session.handle_key(Key::Down, &mut engine);
    for key in [
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Delete,
        Key::Chord,
        Key::Other,
    ] {
        session.handle_key(key, &mut engine);
        assert!(session.is_choosing(), "{key:?}");
    }
    // Moving away and back is still a moved highlight.
    session.handle_key(Key::Up, &mut engine);
    assert_eq!(session.view().highlight, 0);
    assert!(session.is_choosing());
    assert_eq!(
        session.handle_key(Key::Char('2'), &mut engine),
        consumed(Some("ก้น"))
    );
}

#[test]
fn backspace_removes_a_tone_digit_like_any_character() {
    let (mut session, mut engine) = composing("mai2dee0");
    assert_eq!(session.view().preedit, "mai2dee0");
    assert_eq!(session.view().rows[0].text, "ไม่ดี");
    // With the highlight moved, Backspace still edits, and typing goes on from there.
    session.handle_key(Key::Down, &mut engine);
    for left in ["mai2dee", "mai2de", "mai2d", "mai2", "mai"] {
        assert_eq!(
            session.handle_key(Key::Backspace, &mut engine),
            consumed(None)
        );
        assert_eq!(session.view().preedit, left);
        assert!(!session.is_choosing());
    }
    // The digit can be typed again, or another one.
    assert_eq!(
        session.handle_key(Key::Char('4'), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view().preedit, "mai4");
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("ไม่"))
    );
    assert!(!session.is_composing());
}

#[test]
fn a_row_that_uses_part_of_the_buffer_takes_its_tone_digit() {
    // Rows: ไม่ดี, then ไม่ ไหม ใหม่ for `mai2`, then the raw row.
    let (mut session, mut engine) = composing("mai2dee0");
    assert_eq!(
        texts(&session.view()),
        ["ไม่ดี", "ไม่", "ไหม", "ใหม่", "mai2dee0"]
    );
    assert_eq!(pick(&mut session, &mut engine, '3'), consumed(Some("ไหม")));
    // What is left starts with a letter, and the session is typing again.
    assert_eq!(session.view().preedit, "dee0");
    assert!(!session.is_choosing());
    assert_eq!(engine.learned, [learned("mai2dee0", "ไหม", "ไม่ดี")]);
    // A digit now is a tone if it can be one: here it cannot, after a digit.
    assert_eq!(
        session.handle_key(Key::Char('1'), &mut engine),
        consumed(Some("ดี1"))
    );
    assert!(!session.is_composing());

    // More typing after a pick: the digit is the tone of what was typed last.
    let (mut session, mut engine) = composing("mai2dee");
    assert_eq!(pick(&mut session, &mut engine, '2'), consumed(Some("ไม่")));
    assert_eq!(session.view().preedit, "dee");
    assert_eq!(
        session.handle_key(Key::Char('0'), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view().preedit, "dee0");
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("ดี"))
    );
}

#[test]
fn a_row_that_stops_short_of_a_digit_leaves_no_digit_at_the_start() {
    // An engine whose row of the start uses the letters and not the digit after them.
    let mut engine = Fixed::new(&[], &[("ไม่", 3)]);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "mai2'dee");
    assert_eq!(texts(&session.view()), ["ไม่", "mai2'dee"]);
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("ไม่"))
    );
    assert_eq!(session.view().preedit, "dee");
}

#[test]
fn tone_digits_count_towards_the_longest_buffer() {
    let (mut session, mut engine) = composing(&"kon".repeat(21));
    assert_eq!(session.view().preedit.len(), 63);
    assert_eq!(
        session.handle_key(Key::Char('2'), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view().preedit.len(), 64);
    assert!(session.view().preedit.ends_with("kon2"));
    // Full: a letter is swallowed as before, and so is a digit that could be a tone.
    let before = session.view();
    assert_eq!(
        session.handle_key(Key::Char('k'), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view(), before);
    let (mut session, mut engine) = composing(&("kon".repeat(20) + "krai"));
    assert_eq!(session.view().preedit.len(), 64);
    let before = session.view();
    assert_eq!(
        session.handle_key(Key::Char('2'), &mut engine),
        consumed(None)
    );
    assert_eq!(session.view(), before);
    assert!(session.is_composing());
}

#[test]
fn a_click_commits_its_row_in_either_state() {
    let (mut session, mut engine) = composing("kon2");
    assert_eq!(session.select(1, &mut engine), Some("ก้น".to_string()));
    assert!(!session.is_composing());
    let (mut session, mut engine) = composing("kon2");
    session.handle_key(Key::Down, &mut engine);
    assert_eq!(session.select(2, &mut engine), Some("ค้น".to_string()));
    assert!(!session.is_composing());
}

#[test]
fn backspace_deletes_the_last_letter_and_the_only_letter_ends_composing() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(
        session.handle_key(Key::Backspace, &mut engine),
        consumed(None)
    );
    assert_eq!(session.view().preedit, "ko");
    session.handle_key(Key::Backspace, &mut engine);
    assert_eq!(
        session.handle_key(Key::Backspace, &mut engine),
        consumed(None)
    );
    assert!(!session.is_composing());
    assert_eq!(session.view(), View::default());
    assert_eq!(
        session.handle_key(Key::Backspace, &mut engine),
        passed(None)
    );
}

#[test]
fn escape_discards_the_buffer_and_commits_nothing() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(session.handle_key(Key::Escape, &mut engine), consumed(None));
    assert!(!session.is_composing());
    assert_eq!(session.view(), View::default());
    assert!(engine.learned.is_empty());
}

#[test]
fn down_tab_up_shift_tab_move_the_highlight() {
    let (mut session, mut engine) = composing("kon");
    for (key, expected) in [
        (Key::Down, 1),
        (Key::Tab, 2),
        (Key::Up, 1),
        (Key::ShiftTab, 0),
    ] {
        assert_eq!(session.handle_key(key, &mut engine), consumed(None));
        assert_eq!(session.view().highlight, expected, "after {key:?}");
    }
}

#[test]
fn highlight_wraps_on_a_single_page() {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Up, &mut engine);
    assert_eq!(session.view().highlight, 3);
    session.handle_key(Key::Down, &mut engine);
    assert_eq!(session.view().highlight, 0);
}

#[test]
fn left_right_home_end_delete_are_swallowed() {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    let before = session.view();
    for key in [Key::Left, Key::Right, Key::Home, Key::End, Key::Delete] {
        assert_eq!(session.handle_key(key, &mut engine), consumed(None));
        assert_eq!(session.view(), before, "after {key:?}");
    }
}

#[test]
fn other_printable_characters_commit_the_highlighted_row_and_themselves_in_one_string() {
    for c in [',', '.', '?', '7', '0', '-', 'é'] {
        let (mut session, mut engine) = composing("kon");
        session.handle_key(Key::Down, &mut engine);
        assert_eq!(
            session.handle_key(Key::Char(c), &mut engine),
            consumed(Some(&format!("ก้น{c}"))),
            "key {c:?}"
        );
        assert!(!session.is_composing());
        assert_eq!(session.left_context(), &LeftContext::default());
    }
}

#[test]
fn punctuation_on_a_partial_row_commits_the_rest_too() {
    let (mut session, mut engine) = composing("kraikin");
    // Rows: ใครกิน, ใคร (krai), ไกล (krai), raw.
    session.handle_key(Key::Down, &mut engine);
    assert_eq!(
        session.handle_key(Key::Char('!'), &mut engine),
        consumed(Some("ใครกิน!"))
    );
    assert!(!session.is_composing());
    // Only the row the user moved to is a choice; the rest went in as the engine offered it.
    assert_eq!(engine.learned, [learned("kraikin", "ใคร", "ใครกิน")]);
}

#[test]
fn punctuation_on_the_first_row_teaches_nothing() {
    let (mut session, mut engine) = composing("kraikin");
    assert_eq!(
        session.handle_key(Key::Char(','), &mut engine),
        consumed(Some("ใครกิน,"))
    );
    assert!(engine.learned.is_empty());
}

#[test]
fn chords_and_other_keys_are_not_consumed_and_keep_the_buffer() {
    for key in [Key::Chord, Key::Other, Key::Char('\u{7}')] {
        let (mut session, mut engine) = composing("kon");
        session.handle_key(Key::Down, &mut engine);
        let before = session.view();
        assert_eq!(session.handle_key(key, &mut engine), passed(None));
        assert_eq!(session.view(), before, "after {key:?}");
    }
}

// ---- What the engine is told ---------------------------------------------------------------

#[test]
fn accepting_the_first_row_with_space_or_enter_teaches_nothing() {
    for key in [Key::Space, Key::Enter] {
        let mut engine = Recorder::new(ToyEngine::new());
        let mut session = Session::new();
        for _ in 0..3 {
            type_text(&mut session, &mut engine, "kon");
            assert_eq!(session.handle_key(key, &mut engine), consumed(Some("คน")));
        }
        assert!(engine.learned.is_empty(), "{key:?}");
    }
}

#[test]
fn a_digit_pick_teaches_the_whole_buffer_the_pick_and_the_first_row() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(pick(&mut session, &mut engine, '3'), consumed(Some("ค้น")));
    assert_eq!(engine.learned, [learned("kon", "ค้น", "คน")]);
}

#[test]
fn moving_the_highlight_away_and_back_teaches_nothing() {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Down, &mut engine);
    session.handle_key(Key::Up, &mut engine);
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("คน"))
    );
    assert!(engine.learned.is_empty());
}

#[test]
fn the_raw_latin_row_teaches_nothing() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(pick(&mut session, &mut engine, '4'), consumed(Some("kon")));
    let (mut moved, mut moved_engine) = composing("kon");
    for _ in 0..3 {
        moved.handle_key(Key::Down, &mut moved_engine);
    }
    assert_eq!(
        moved.handle_key(Key::Enter, &mut moved_engine),
        consumed(Some("kon"))
    );
    assert!(engine.learned.is_empty() && moved_engine.learned.is_empty());
}

/// seam-2: a word that shares its last consonant with the rest reads letters past the part
/// of the buffer its row uses up. The engine must get the whole buffer to find them.
#[test]
fn a_prefix_row_that_shares_a_consonant_is_taught_with_the_whole_buffer() {
    struct Shared;
    impl Convert for Shared {
        fn convert(&self, latin: &str, _left: &LeftContext) -> Conversion {
            let row = |text: &str, used: usize, read: usize| Candidate {
                text: text.into(),
                latin_len: used,
                words: vec![CandidateWord {
                    text: text.into(),
                    latin: 0..read.min(latin.len()),
                }],
                cost: 0.0,
            };
            Conversion {
                full: vec![],
                // วา uses "wa"; วัน also uses "wa" but reads "wan", sharing the n of "nee".
                prefix: vec![row("วา", 2, 2), row("วัน", 2, 3)],
                ..Conversion::default()
            }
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
    let mut engine = Recorder::new(Shared);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "wanee");
    assert_eq!(pick(&mut session, &mut engine, '2'), consumed(Some("วัน")));
    assert_eq!(engine.learned, [learned("wanee", "วัน", "วา")]);
    assert_eq!(session.view().preedit, "nee");
}

// ---- Keys while not composing --------------------------------------------------------------

/// A session whose left context is the word คน, not composing.
fn after_commit() -> (Session, Recorder<ToyEngine>) {
    let (mut session, mut engine) = composing("kon");
    session.handle_key(Key::Space, &mut engine);
    assert_eq!(
        session.left_context().last_word.as_deref(),
        Some("คน"),
        "a commit sets the left context"
    );
    (session, engine)
}

#[test]
fn a_letter_starts_a_buffer() {
    for c in ['k', 'K', 'z'] {
        let mut engine = ToyEngine::new();
        let mut session = Session::new();
        assert_eq!(
            session.handle_key(Key::Char(c), &mut engine),
            consumed(None)
        );
        assert!(session.is_composing());
        assert_eq!(session.view().preedit, c.to_string());
    }
}

#[test]
fn space_passes_through_and_keeps_the_left_context() {
    let (mut session, mut engine) = after_commit();
    assert_eq!(session.handle_key(Key::Space, &mut engine), passed(None));
    assert_eq!(session.left_context().last_word.as_deref(), Some("คน"));
    type_text(&mut session, &mut engine, "kin");
    assert_eq!(
        engine.last_convert(),
        (
            "kin".to_string(),
            LeftContext {
                last_word: Some("คน".to_string()),
                at_start: false
            }
        )
    );
}

#[test]
fn every_other_key_passes_through_and_clears_the_left_context() {
    let keys = [
        Key::Char('1'),
        Key::Char('6'),
        Key::Char('\''),
        Key::Char(','),
        Key::Enter,
        Key::ShiftEnter,
        Key::Backspace,
        Key::Escape,
        Key::Tab,
        Key::ShiftTab,
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Delete,
        Key::PageUp,
        Key::PageDown,
        Key::Chord,
        Key::Other,
    ];
    for key in keys {
        let (mut session, mut engine) = after_commit();
        assert_eq!(
            session.handle_key(key, &mut engine),
            passed(None),
            "{key:?}"
        );
        assert!(!session.is_composing(), "{key:?}");
        assert_eq!(
            session.left_context(),
            &LeftContext::default(),
            "{key:?} clears the left context"
        );
    }
}

// ---- Arrangement ---------------------------------------------------------------------------

#[test]
fn one_word_best_shows_five_full_readings_then_prefix_then_the_rest() {
    let mut engine = Fixed::counted(7, 3);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "abc");
    let view = session.view();
    assert_eq!(texts(&view), ["f0", "f1", "f2", "f3", "f4", "abc"]);
    assert_eq!(raw_rows(&view), [5]);
    session.handle_key(Key::PageDown, &mut engine);
    assert_eq!(texts(&session.view()), ["p0", "p1", "p2", "f5", "f6"]);
}

/// rows-1: the engine leaves a word out of `prefix` when it is in `full`, so a one-word
/// reading of the whole buffer behind a several-word best must still be on some row.
#[test]
fn a_one_word_reading_behind_a_several_word_best_is_offered() {
    let mut engine = Fixed::new(
        &[("a", 2), ("b", 2), ("c", 2), ("d", 1), ("e", 1)],
        &[("p", 1)],
    );
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "xy");
    assert_eq!(texts(&session.view()), ["a", "b", "c", "p", "d", "xy"]);
    assert_eq!(raw_rows(&session.view()), [5]);
    session.handle_key(Key::PageDown, &mut engine);
    assert_eq!(texts(&session.view()), ["e"]);
}

/// rows-2: a several-word best shows only three full readings, so that the first words
/// (the prefix rows) stay on page one for word-by-word picking. The other full readings
/// come after the prefix rows.
#[test]
fn several_word_best_keeps_prefix_rows_on_page_one() {
    let mut engine = Fixed::new(
        &[("a", 2), ("b", 2), ("c", 2), ("d", 1), ("e", 1)],
        &[("p0", 1), ("p1", 1), ("p2", 1), ("p3", 1)],
    );
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "xy");
    assert_eq!(texts(&session.view()), ["a", "b", "c", "p0", "p1", "xy"]);
    assert_eq!(raw_rows(&session.view()), [5]);
    session.handle_key(Key::PageDown, &mut engine);
    assert_eq!(texts(&session.view()), ["p2", "p3", "d", "e"]);
}

#[test]
fn no_readings_leaves_the_latin_as_the_only_row() {
    let mut engine = ToyEngine::new();
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "zzz");
    let view = session.view();
    assert_eq!(
        view.rows,
        [Row {
            text: "zzz".into(),
            raw: true
        }]
    );
    assert!(!view.has_prev_page && !view.has_next_page);
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("zzz"))
    );
    assert!(engine.learned.is_empty());
}

#[test]
fn prefix_only_readings_come_before_the_latin() {
    let (session, _engine) = composing("konzz");
    assert_eq!(texts(&session.view()), ["คน", "ก้น", "ค้น", "konzz"]);
    assert_eq!(raw_rows(&session.view()), [3]);
}

// ---- Paging --------------------------------------------------------------------------------

#[test]
fn paging_across_three_pages() {
    // 5 full + 12 prefix + the Latin = 18 rows = 3 full pages.
    let mut engine = Fixed::counted(5, 12);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "abc");

    let view = session.view();
    assert_eq!(texts(&view), ["f0", "f1", "f2", "f3", "f4", "abc"]);
    assert!(!view.has_prev_page && view.has_next_page);

    assert_eq!(
        session.handle_key(Key::PageDown, &mut engine),
        consumed(None)
    );
    let view = session.view();
    assert_eq!(texts(&view), ["p0", "p1", "p2", "p3", "p4", "p5"]);
    assert!(view.has_prev_page && view.has_next_page);
    assert_eq!(view.highlight, 0);
    assert!(raw_rows(&view).is_empty());

    session.handle_key(Key::PageDown, &mut engine);
    let view = session.view();
    assert_eq!(texts(&view), ["p6", "p7", "p8", "p9", "p10", "p11"]);
    assert!(view.has_prev_page && !view.has_next_page);

    // PageDown on the last page stays.
    session.handle_key(Key::Down, &mut engine);
    session.handle_key(Key::PageDown, &mut engine);
    assert_eq!(session.view().rows[0].text, "p6");
    assert_eq!(session.view().highlight, 1);

    // A digit commits that row of the current page.
    let mut on_page_three = session.clone();
    assert_eq!(
        on_page_three.handle_key(Key::Char('3'), &mut engine),
        consumed(Some("p8"))
    );

    session.handle_key(Key::PageUp, &mut engine);
    assert_eq!(session.view().rows[0].text, "p0");
    session.handle_key(Key::PageUp, &mut engine);
    assert_eq!(session.view().rows[0].text, "f0");
    session.handle_key(Key::Down, &mut engine);
    assert_eq!(session.handle_key(Key::PageUp, &mut engine), consumed(None));
    assert_eq!(session.view().rows[0].text, "f0");
    assert_eq!(session.view().highlight, 1, "PageUp on page one stays");
}

#[test]
fn a_short_last_page_shows_only_its_rows() {
    let mut engine = Fixed::counted(5, 2);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "abc");
    session.handle_key(Key::PageDown, &mut engine);
    let view = session.view();
    assert_eq!(texts(&view), ["p0", "p1"]);
    assert_eq!(
        session.handle_key(Key::Char('4'), &mut engine),
        consumed(None)
    );
    assert_eq!(
        session.view(),
        view,
        "a digit past the short page is swallowed"
    );
}

#[test]
fn highlight_turns_the_page_at_its_ends_and_wraps() {
    let mut engine = Fixed::counted(5, 8);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "abc");
    // 14 rows: page one (6), page two (6), page three (2).

    for _ in 0..5 {
        session.handle_key(Key::Down, &mut engine);
    }
    assert_eq!(session.view().highlight, 5);
    assert_eq!(session.view().rows[5].text, "abc");

    session.handle_key(Key::Tab, &mut engine);
    let view = session.view();
    assert_eq!(view.rows[0].text, "p0");
    assert_eq!(view.highlight, 0);

    session.handle_key(Key::ShiftTab, &mut engine);
    let view = session.view();
    assert_eq!(view.rows[0].text, "f0");
    assert_eq!(view.highlight, 5);

    // Up from the first row of the first page goes to the last row of the last page.
    for _ in 0..5 {
        session.handle_key(Key::Up, &mut engine);
    }
    assert_eq!(session.view().highlight, 0);
    session.handle_key(Key::Up, &mut engine);
    let view = session.view();
    assert_eq!(texts(&view), ["p6", "p7"]);
    assert_eq!(view.highlight, 1);

    // Down from there goes back to the first row of the first page.
    session.handle_key(Key::Down, &mut engine);
    let view = session.view();
    assert_eq!(view.rows[0].text, "f0");
    assert_eq!(view.highlight, 0);
}

#[test]
fn space_commits_the_highlight_on_a_later_page() {
    let mut engine = Fixed::counted(5, 8);
    let mut session = Session::new();
    type_text(&mut session, &mut engine, "abc");
    session.handle_key(Key::PageDown, &mut engine);
    session.handle_key(Key::Down, &mut engine);
    // p1 uses one byte: "bc" keeps composing.
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("p1"))
    );
    assert_eq!(session.view().preedit, "bc");
    assert_eq!(session.view().highlight, 0);
    assert!(!session.view().has_prev_page);
}

// ---- Partial commits and the left context --------------------------------------------------

#[test]
fn partial_commit_keeps_composing_the_rest() {
    let (mut session, mut engine) = composing("kraikin");
    assert_eq!(texts(&session.view()), ["ใครกิน", "ใคร", "ไกล", "kraikin"]);

    assert_eq!(pick(&mut session, &mut engine, '2'), consumed(Some("ใคร")));
    assert!(session.is_composing());
    let view = session.view();
    assert_eq!(view.preedit, "kin");
    assert_eq!(texts(&view), ["กิน", "kin"]);
    assert_eq!(view.highlight, 0);
    assert_eq!(engine.learned, [learned("kraikin", "ใคร", "ใครกิน")]);
    assert_eq!(
        engine.last_convert(),
        (
            "kin".to_string(),
            LeftContext {
                last_word: Some("ใคร".to_string()),
                at_start: false
            }
        )
    );

    // Continue typing onto the rest, then commit it.
    type_text(&mut session, &mut engine, "kai");
    assert_eq!(session.view().preedit, "kinkai");
    assert_eq!(engine.last_convert().1.last_word.as_deref(), Some("ใคร"));
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("กินไก่"))
    );
    assert!(!session.is_composing());
    assert_eq!(engine.learned.len(), 1, "the rest went in as the first row");
}

#[test]
fn the_last_word_of_a_commit_is_the_next_left_context() {
    let (mut session, mut engine) = composing("kraikinkai");
    session.handle_key(Key::Space, &mut engine);
    assert_eq!(session.left_context().last_word.as_deref(), Some("ไก่"));
    type_text(&mut session, &mut engine, "dee");
    assert_eq!(
        engine.last_convert(),
        (
            "dee".to_string(),
            LeftContext {
                last_word: Some("ไก่".to_string()),
                at_start: false
            }
        )
    );
}

#[test]
fn partial_commit_drops_a_leading_apostrophe_of_the_rest() {
    let (mut session, mut engine) = composing("kon'kin");
    // Rows: no full reading; คน ก้น ค้น use "kon".
    assert_eq!(
        session.handle_key(Key::Space, &mut engine),
        consumed(Some("คน"))
    );
    assert_eq!(session.view().preedit, "kin");
}

#[test]
fn a_reading_that_claims_no_or_too_many_bytes_uses_the_whole_buffer() {
    for latin_len in [0, 99] {
        struct Odd(usize);
        impl Convert for Odd {
            fn convert(&self, _latin: &str, _left: &LeftContext) -> Conversion {
                Conversion {
                    full: vec![Candidate {
                        text: "x".into(),
                        latin_len: self.0,
                        words: vec![],
                        cost: 0.0,
                    }],
                    prefix: vec![],
                    ..Conversion::default()
                }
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
        let mut engine = Recorder::new(Odd(latin_len));
        let mut session = Session::new();
        type_text(&mut session, &mut engine, "ab");
        assert_eq!(
            session.handle_key(Key::Space, &mut engine),
            consumed(Some("x"))
        );
        assert!(!session.is_composing());
        assert!(engine.learned.is_empty());
        assert_eq!(session.left_context().last_word.as_deref(), Some("x"));
    }
}

// ---- Clicks and reset ----------------------------------------------------------------------

#[test]
fn select_commits_a_row_of_the_current_page() {
    let (mut session, mut engine) = composing("kon");
    assert_eq!(session.select(3, &mut engine), Some("kon".into()));
    assert!(!session.is_composing());

    let (mut session, mut engine) = composing("kon");
    assert_eq!(session.select(4, &mut engine), None);
    assert_eq!(session.select(PAGE_SIZE, &mut engine), None);
    assert!(session.is_composing());
    assert_eq!(session.select(1, &mut engine), Some("ก้น".into()));
    assert_eq!(engine.learned, [learned("kon", "ก้น", "คน")]);

    let mut idle = Session::new();
    assert_eq!(idle.select(0, &mut engine), None);
}

#[test]
fn reset_mid_composition_discards_everything_and_commits_nothing() {
    let (mut session, mut engine) = after_commit();
    type_text(&mut session, &mut engine, "kin");
    session.reset();
    assert!(!session.is_composing());
    assert_eq!(session.view(), View::default());
    assert_eq!(session.left_context(), &LeftContext::default());
    assert!(engine.learned.is_empty(), "a reset teaches nothing");
    type_text(&mut session, &mut engine, "kai");
    assert_eq!(engine.last_convert().1, LeftContext::default());
}

/// A one-word candidate of the whole buffer with this cost.
fn whole(text: &str, cost: f32) -> Candidate {
    Candidate {
        text: text.into(),
        latin_len: 5,
        words: vec![CandidateWord {
            text: text.into(),
            latin: 0..5,
        }],
        cost,
    }
}

fn row_texts(conversion: Conversion) -> (Vec<String>, usize) {
    let (rows, raw_at) = kunchai_core::session::rows("latin", conversion);
    (rows.into_iter().map(|row| row.text).collect(), raw_at)
}

#[test]
fn completions_join_the_whole_buffer_rows_by_cost_after_the_first_full_reading() {
    let conversion = Conversion {
        full: vec![whole("f0", 5.0), whole("f1", 6.0), whole("f2", 9.0)],
        prefix: vec![whole("p0", 7.0)],
        completions: vec![
            whole("c0", 1.0),
            whole("c1", 6.5),
            whole("c2", 8.0),
            whole("c3", 10.0),
        ],
        completion_first: false,
    };
    let (rows, raw_at) = row_texts(conversion);
    // The first full reading leads although c0 costs less; five whole rows, as the first is
    // one word; then the raw Latin. f2, which the first page showed without completions,
    // starts the second page, before the prefix row; then the rest.
    assert_eq!(
        rows,
        ["f0", "c0", "f1", "c1", "c2", "latin", "f2", "p0", "c3"]
    );
    assert_eq!(raw_at, 5);
}

#[test]
fn a_full_reading_left_over_without_completions_stays_after_the_prefix_rows() {
    let several = |text: &str, cost: f32| Candidate {
        words: vec![
            CandidateWord {
                text: "a".into(),
                latin: 0..2,
            },
            CandidateWord {
                text: text.into(),
                latin: 2..5,
            },
        ],
        ..whole(text, cost)
    };
    let conversion = Conversion {
        full: (0..5)
            .map(|n| several(&format!("f{n}"), n as f32))
            .collect(),
        prefix: vec![whole("p0", 7.0), whole("p1", 8.0), whole("p2", 9.0)],
        completions: vec![whole("c0", 0.5)],
        completion_first: false,
    };
    // The first row is several words: three whole rows. f2 is pushed by c0 and starts the
    // second page; f3 and f4 were after the prefix rows without completions and stay there.
    assert_eq!(
        row_texts(conversion).0,
        [
            "f0", "c0", "f1", "p0", "p1", "latin", "f2", "p2", "f3", "f4"
        ]
    );
}

#[test]
fn with_no_full_reading_three_completions_lead_then_the_prefix_rows() {
    let conversion = Conversion {
        full: vec![],
        prefix: vec![whole("p0", 1.0), whole("p1", 1.5)],
        completions: (0..5).map(|n| whole(&format!("c{n}"), n as f32)).collect(),
        completion_first: false,
    };
    assert_eq!(
        row_texts(conversion).0,
        ["c0", "c1", "c2", "p0", "p1", "latin", "c3", "c4"]
    );
}

#[test]
fn a_completion_picked_twice_goes_before_the_full_reading_that_led() {
    let conversion = Conversion {
        full: vec![whole("f0", 1.0), whole("f1", 2.0)],
        prefix: vec![],
        completions: vec![whole("c0", 9.0), whole("c1", 1.5)],
        completion_first: true,
    };
    assert_eq!(row_texts(conversion).0, ["c0", "f0", "c1", "f1", "latin"]);
    // The reading that led is second even when completions cost less than it.
    let conversion = Conversion {
        full: vec![whole("f0", 5.0), whole("f1", 6.0)],
        prefix: vec![],
        completions: vec![whole("c0", 9.0), whole("c1", 1.0), whole("c2", 2.0)],
        completion_first: true,
    };
    assert_eq!(
        row_texts(conversion).0,
        ["c0", "f0", "c1", "c2", "f1", "latin"]
    );
}

#[test]
fn without_completions_the_rows_are_as_before() {
    let several = Candidate {
        words: vec![
            CandidateWord {
                text: "a".into(),
                latin: 0..2,
            },
            CandidateWord {
                text: "b".into(),
                latin: 2..5,
            },
        ],
        ..whole("ab", 1.0)
    };
    let conversion = Conversion {
        full: vec![
            several,
            whole("f1", 2.0),
            whole("f2", 3.0),
            whole("f3", 4.0),
        ],
        prefix: vec![whole("p0", 1.0), whole("p1", 2.0)],
        ..Conversion::default()
    };
    // The first reading is several words: three whole rows before the prefix rows.
    assert_eq!(
        row_texts(conversion).0,
        ["ab", "f1", "f2", "p0", "p1", "latin", "f3"]
    );
}
