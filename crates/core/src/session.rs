//! Key in, state out: what each key does while composing, which candidates are shown, and
//! what gets committed. See docs/spec.md, "Session".
//!
//! A `Session` belongs to one text field. It holds the Latin buffer, the candidates the engine
//! offered for it, the highlighted row and the left context. The engine is passed in with each
//! call, so many sessions can share one engine.
//!
//! While composing, a session is typing or choosing. It is typing until a key moves the
//! highlight: a digit `0` to `4` right after a letter is then the tone of the syllable that
//! ends there, and goes into the buffer. From then on it is choosing, until the buffer changes:
//! a digit `1` to `6` then commits that row of the page.

use crate::convert::{Candidate, Conversion, Convert, LeftContext, MAX_BUFFER};
use crate::prelude::*;

/// How many rows one page of candidates holds.
pub const PAGE_SIZE: usize = 6;

/// How many whole-buffer readings come before the prefix rows when the best is one word.
const FULL_ONE_WORD: usize = 5;
/// The same when the best is several words.
const FULL_SEVERAL_WORDS: usize = 3;

/// A key press, as the session sees it. The host maps its own key events onto these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// A printable character with no Ctrl, Alt or Super held: a letter (in the case typed),
    /// a digit, an apostrophe or any other printable character.
    Char(char),
    Space,
    Enter,
    ShiftEnter,
    Backspace,
    Escape,
    Tab,
    ShiftTab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Delete,
    PageUp,
    PageDown,
    /// Any key pressed with Ctrl, Alt or Super held.
    Chord,
    /// A key that is none of the above and types no character, such as a function key or the
    /// compose key. It is never consumed.
    Other,
}

/// What a key or a click did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct KeyResult {
    /// True when the host must not pass the key on to the application.
    pub consumed: bool,
    /// Text to commit. When `consumed` is false the host commits it first, then passes the
    /// key on. The session itself never asks for both: a key that ends a composition and
    /// types a character comes back consumed, with the character at the end of `commit`, so
    /// the two reach the application as one string and cannot be reordered.
    pub commit: Option<String>,
}

/// One row of the candidate list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// The text the row commits.
    pub text: String,
    /// True for the row that commits the Latin buffer as typed.
    pub raw: bool,
}

/// What the host shows: the preedit and the current page of candidates.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct View {
    /// The Latin buffer as typed. Empty when not composing.
    pub preedit: String,
    /// The rows of the current page, at most [`PAGE_SIZE`]. Empty when not composing.
    pub rows: Vec<Row>,
    /// The highlighted row, as an index into `rows`. 0 when there are no rows.
    pub highlight: usize,
    /// True when there is a page before this one.
    pub has_prev_page: bool,
    /// True when there is a page after this one.
    pub has_next_page: bool,
    /// True while digits `1` to `6` pick rows (the session is choosing): only then does the
    /// host number the rows. False while typing, when a digit is a tone, and when not
    /// composing.
    pub choosing: bool,
}

/// One text field's composition. See the module note.
#[derive(Clone, Debug, Default)]
pub struct Session {
    /// The Latin typed so far: ASCII letters, apostrophes and tone digits (`0` to `4`, each
    /// right after a letter), at most [`MAX_BUFFER`] bytes. It never starts with a digit.
    buffer: String,
    /// Every row, in display order; the raw Latin row has an empty `words` and is marked by
    /// `raw_at`. Pages are consecutive runs of [`PAGE_SIZE`] rows.
    rows: Vec<Candidate>,
    /// The index in `rows` of the raw Latin row.
    raw_at: usize,
    /// The highlighted row, as an index into `rows`.
    cursor: usize,
    /// True once a key has moved the highlight, until the buffer changes: see the module
    /// note.
    choosing: bool,
    /// What was committed just before the buffer.
    left: LeftContext,
}

impl Session {
    /// A session with an empty buffer and no left context.
    pub fn new() -> Session {
        Session::default()
    }

    /// True while there is a Latin buffer.
    pub fn is_composing(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// True while a digit `1` to `6` commits a row: a key has moved the highlight since the
    /// buffer last changed. False while a digit is a tone, and when not composing.
    pub fn is_choosing(&self) -> bool {
        self.choosing
    }

    /// The left context the next conversion will be given.
    pub fn left_context(&self) -> &LeftContext {
        &self.left
    }

    /// Discards the buffer and the left context. Commits nothing.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.rows.clear();
        self.raw_at = 0;
        self.cursor = 0;
        self.choosing = false;
        self.left = LeftContext::default();
    }

    /// The preedit and the current page of candidates.
    pub fn view(&self) -> View {
        if !self.is_composing() {
            return View::default();
        }
        let page = self.cursor / PAGE_SIZE;
        let start = page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.rows.len());
        View {
            preedit: self.buffer.clone(),
            rows: (start..end)
                .map(|at| Row {
                    text: self.rows[at].text.clone(),
                    raw: at == self.raw_at,
                })
                .collect(),
            highlight: self.cursor - start,
            has_prev_page: page > 0,
            has_next_page: end < self.rows.len(),
            choosing: self.choosing,
        }
    }

    /// Applies one key. See docs/spec.md, "Keys while composing" and "Keys while not
    /// composing".
    pub fn handle_key(&mut self, key: Key, engine: &mut dyn Convert) -> KeyResult {
        let key = match key {
            Key::Char(' ') => Key::Space,
            Key::Char(c) if c.is_control() => Key::Other,
            other => other,
        };
        if self.is_composing() {
            self.key_composing(key, engine)
        } else {
            self.key_idle(key, engine)
        }
    }

    /// Commits a row of the current page, as a mouse click on it does. A row that is not on
    /// the page commits nothing.
    pub fn select(&mut self, row_on_page: usize, engine: &mut dyn Convert) -> Option<String> {
        if row_on_page >= PAGE_SIZE {
            return None;
        }
        let at = self.page_start() + row_on_page;
        if !self.is_composing() || at >= self.rows.len() {
            return None;
        }
        Some(self.commit_row(at, engine))
    }

    fn key_idle(&mut self, key: Key, engine: &mut dyn Convert) -> KeyResult {
        match key {
            Key::Char(c) if c.is_ascii_alphabetic() => {
                self.buffer.push(c);
                self.refresh(engine);
                consumed(None)
            }
            Key::Space => passed(None),
            _ => {
                self.left = LeftContext::default();
                passed(None)
            }
        }
    }

    fn key_composing(&mut self, key: Key, engine: &mut dyn Convert) -> KeyResult {
        match key {
            Key::Char(c) if c.is_ascii_alphabetic() || c == '\'' => {
                if self.buffer.len() < MAX_BUFFER {
                    self.buffer.push(c);
                    self.refresh(engine);
                }
                consumed(None)
            }
            Key::Space | Key::Enter => {
                let text = self.commit_row(self.cursor, engine);
                consumed(Some(text))
            }
            Key::ShiftEnter => {
                let text = self.commit_row(self.raw_at, engine);
                consumed(Some(text))
            }
            Key::Char(c @ '1'..='6') if self.choosing => {
                let row_on_page = c as usize - '1' as usize;
                consumed(self.select(row_on_page, engine))
            }
            Key::Char(c @ '0'..='4') if !self.choosing && self.ends_in_a_letter() => {
                if self.buffer.len() < MAX_BUFFER {
                    self.buffer.push(c);
                    self.refresh(engine);
                }
                consumed(None)
            }
            Key::Backspace => {
                self.buffer.pop();
                self.refresh(engine);
                consumed(None)
            }
            Key::Escape => {
                self.buffer.clear();
                self.refresh(engine);
                consumed(None)
            }
            Key::Down | Key::Tab => {
                self.cursor = (self.cursor + 1) % self.rows.len();
                self.choosing = true;
                consumed(None)
            }
            Key::Up | Key::ShiftTab => {
                self.cursor = (self.cursor + self.rows.len() - 1) % self.rows.len();
                self.choosing = true;
                consumed(None)
            }
            Key::PageDown => {
                let next = self.page_start() + PAGE_SIZE;
                if next < self.rows.len() {
                    self.cursor = next;
                }
                self.choosing = true;
                consumed(None)
            }
            Key::PageUp => {
                if self.page_start() > 0 {
                    self.cursor = self.page_start() - PAGE_SIZE;
                }
                self.choosing = true;
                consumed(None)
            }
            Key::Left | Key::Right | Key::Home | Key::End | Key::Delete => consumed(None),
            Key::Char(c) => {
                // The highlighted row, then the first row of whatever is left, then the
                // character itself, all in one string: a commit followed by a forwarded key
                // can arrive in the wrong order in Wayland clients when keys come fast.
                let mut text = self.commit_row(self.cursor, engine);
                while self.is_composing() {
                    text.push_str(&self.commit_row(self.cursor, engine));
                }
                text.push(c);
                self.left = LeftContext::default();
                consumed(Some(text))
            }
            Key::Chord | Key::Other => passed(None),
        }
    }

    /// Whether the last character of the buffer is a letter: a tone digit can follow it.
    fn ends_in_a_letter(&self) -> bool {
        (self.buffer.as_bytes().last()).is_some_and(u8::is_ascii_alphabetic)
    }

    /// The index in `rows` of the first row of the current page.
    fn page_start(&self) -> usize {
        self.cursor / PAGE_SIZE * PAGE_SIZE
    }

    /// Commits `rows[at]` and returns its text. A row that uses part of the buffer leaves the
    /// rest composing, converted with the committed word as left context. The row takes the
    /// tone digits and apostrophes after its letters with it: the rest starts with a letter.
    ///
    /// The engine is told (`learn`) only when the row is not the first: the user then chose
    /// it over the engine's first reading. Accepting the first row teaches nothing, and the
    /// raw Latin row is not a reading. `learn` gets the whole buffer, because the words'
    /// letter ranges may run past the part the row uses (a shared consonant).
    fn commit_row(&mut self, at: usize, engine: &mut dyn Convert) -> String {
        let row = self.rows[at].clone();
        if at == self.raw_at {
            self.buffer.clear();
            self.left = LeftContext::default();
        } else {
            let used = if row.latin_len == 0 || row.latin_len > self.buffer.len() {
                self.buffer.len()
            } else {
                row.latin_len
            };
            if at != 0 {
                let over = (self.raw_at != 0).then(|| &self.rows[0]);
                engine.learn(&self.buffer, &self.left, &row, over);
            }
            let last_word = row.words.last().map_or(&row.text, |word| &word.text);
            self.left = LeftContext {
                last_word: Some(last_word.clone()),
                at_start: false,
            };
            let between = |c: char| c == '\'' || c.is_ascii_digit();
            let rest = self.buffer[used..].trim_start_matches(between).to_string();
            self.buffer = rest;
        }
        self.refresh(engine);
        row.text
    }

    /// Converts the buffer again and puts the highlight on the first row, so the session is
    /// typing again. Clears the rows when the buffer is empty.
    fn refresh(&mut self, engine: &mut dyn Convert) {
        self.cursor = 0;
        self.choosing = false;
        self.rows.clear();
        self.raw_at = 0;
        if self.buffer.is_empty() {
            return;
        }
        let conversion = engine.convert(&self.buffer, &self.left);
        (self.rows, self.raw_at) = rows(&self.buffer, conversion);
    }
}

/// The rows a session shows for a conversion of `buffer`, in order, and the index of the raw
/// Latin row among them. See docs/spec.md, "Display".
///
/// The readings of the whole buffer come first: the readings of `full` and the completions,
/// merged by cost, except that the first of `full` leads when there is one (and the first
/// completion leads instead when `completion_first` says it was picked there twice, with the
/// first of `full` second). Up to 5 of them when the first row is one word, up to 3 when it
/// is several (so the first words stay on page one for picking word by word). Then the
/// one-word readings of the buffer's start, then the rest of the whole-buffer readings,
/// except that a reading of `full` that completions push off the first page comes straight
/// after it. The engine leaves out of `prefix` any word that is in `full`, so no reading may
/// be dropped: it could not be reached at all. The raw Latin row is the last row of the first
/// page, or the last row when there are fewer.
pub fn rows(buffer: &str, conversion: Conversion) -> (Vec<Candidate>, usize) {
    let completion_leads = conversion.completion_leads();
    let Conversion {
        full,
        mut prefix,
        completions,
        ..
    } = conversion;
    // The readings of `full` the first page shows when there are no completions.
    let alone: Vec<String> = (full.iter().take(whole_rows(full.first())))
        .map(|reading| reading.text.clone())
        .collect();
    let mut full = full.into_iter().peekable();
    let mut completions = completions.into_iter().peekable();
    let mut whole: Vec<Candidate> = Vec::new();
    // A completion put first by the user's picks is followed by the reading it was put
    // before, so that reading stays one row away.
    if completion_leads {
        whole.extend(completions.next());
    }
    whole.extend(full.next());
    loop {
        let completion_next = match (full.peek(), completions.peek()) {
            (Some(exact), Some(completion)) => completion.cost < exact.cost,
            (None, Some(_)) => true,
            (_, None) => false,
        };
        let next = match completion_next {
            true => completions.next(),
            false => full.next(),
        };
        let Some(next) = next else {
            break;
        };
        whole.push(next);
    }
    let cap = match alone.is_empty() {
        true => FULL_SEVERAL_WORDS,
        false => whole_rows(whole.first()),
    };
    let later = whole.split_off(cap.min(whole.len()));
    let (pushed, later): (Vec<Candidate>, Vec<Candidate>) =
        (later.into_iter()).partition(|row| alone.contains(&row.text));
    let room = (PAGE_SIZE - 1).saturating_sub(whole.len());
    let prefix_later = prefix.split_off(room.min(prefix.len()));
    let mut rows = whole;
    rows.extend(prefix);
    rows.extend(pushed);
    rows.extend(prefix_later);
    rows.extend(later);
    let raw_at = rows.len().min(PAGE_SIZE - 1);
    rows.insert(
        raw_at,
        Candidate {
            text: buffer.to_string(),
            latin_len: buffer.len(),
            words: Vec::new(),
            cost: f32::INFINITY,
        },
    );
    (rows, raw_at)
}

/// How many readings of the whole buffer go before the one-word readings of its start, when
/// the first of them is `first`.
fn whole_rows(first: Option<&Candidate>) -> usize {
    match first.is_some_and(|first| first.words.len() > 1) {
        true => FULL_SEVERAL_WORDS,
        false => FULL_ONE_WORD,
    }
}

fn consumed(commit: Option<String>) -> KeyResult {
    KeyResult {
        consumed: true,
        commit,
    }
}

fn passed(commit: Option<String>) -> KeyResult {
    KeyResult {
        consumed: false,
        commit,
    }
}
