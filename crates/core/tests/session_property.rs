//! 50,000 random keys, clicks and resets against the session, checking after each that its
//! state is one the host can render.

use kunchai_core::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use kunchai_core::session::{Key, PAGE_SIZE, Session};
use kunchai_core::toy::ToyEngine;

/// xorshift64: a tiny deterministic generator, so a failure reproduces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Offers many readings of varying length for any buffer, so paging is exercised.
struct Many;

impl Convert for Many {
    fn convert(&self, latin: &str, _left: &LeftContext) -> Conversion {
        let n = latin.len();
        let full = (0..n % 7)
            .map(|i| Candidate {
                text: format!("full{i}"),
                latin_len: n,
                words: (0..=i % 3)
                    .map(|_| CandidateWord {
                        text: "w".into(),
                        latin: 0..n,
                    })
                    .collect(),
                cost: i as f32,
            })
            .collect();
        let prefix = (1..n)
            .flat_map(|len| {
                (0..2).map(move |k| Candidate {
                    text: format!("pre{len}.{k}"),
                    latin_len: len,
                    words: vec![CandidateWord {
                        text: format!("pre{len}.{k}"),
                        latin: 0..len,
                    }],
                    cost: k as f32,
                })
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
        latin: &str,
        _left: &LeftContext,
        picked: &Candidate,
        over: Option<&Candidate>,
    ) {
        assert!(!latin.is_empty(), "learn with an empty buffer");
        assert!(latin.len() <= 64);
        assert!(!picked.text.is_empty());
        for word in &picked.words {
            assert!(word.latin.end <= latin.len(), "a word read past the buffer");
        }
        let over = over.expect("a pick is always made over a first row");
        assert_ne!(over.text, picked.text, "the first row is never taught");
    }
}

const SPECIAL: &[Key] = &[
    Key::Space,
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

const PRINTABLE: &[char] = &[
    '\'', '1', '2', '3', '4', '5', '6', '7', '0', ',', '.', '!', '-', ' ', 'é', 'ก', '\u{7}',
];

const LETTERS: &[u8] = b"konraikinmaechopdeeKAIzxq";

fn random_key(rng: &mut Rng) -> Key {
    match rng.below(10) {
        0..=5 => Key::Char(LETTERS[rng.below(LETTERS.len())] as char),
        6 | 7 => SPECIAL[rng.below(SPECIAL.len())],
        _ => Key::Char(PRINTABLE[rng.below(PRINTABLE.len())]),
    }
}

fn check(session: &Session, step: usize) {
    let view = session.view();
    assert!(view.preedit.is_ascii(), "step {step}: preedit not ASCII");
    assert!(view.preedit.len() <= 64, "step {step}: preedit too long");
    // A digit in the buffer is a tone: 0 to 4, right after a letter.
    let typed = view.preedit.as_bytes();
    for (at, byte) in typed.iter().enumerate() {
        if byte.is_ascii_digit() {
            assert!(matches!(byte, b'0'..=b'4'), "step {step}: {}", view.preedit);
            assert!(
                at > 0 && typed[at - 1].is_ascii_alphabetic(),
                "step {step}: a digit not after a letter in {}",
                view.preedit
            );
        }
    }
    assert!(
        session.is_composing() || !session.is_choosing(),
        "step {step}: choosing with nothing to choose from"
    );
    if session.is_composing() {
        assert!(!view.rows.is_empty(), "step {step}: composing with no rows");
        assert!(view.rows.len() <= PAGE_SIZE, "step {step}: page too long");
        assert!(
            view.highlight < view.rows.len(),
            "step {step}: highlight {} of {}",
            view.highlight,
            view.rows.len()
        );
        assert!(!view.preedit.is_empty(), "step {step}");
        if !view.has_prev_page {
            assert_eq!(
                view.rows.iter().filter(|row| row.raw).count(),
                1,
                "step {step}: the first page has exactly one Latin row"
            );
        }
    } else {
        assert!(view.preedit.is_empty(), "step {step}");
        assert!(
            view.rows.is_empty(),
            "step {step}: rows while not composing"
        );
        assert_eq!(view.highlight, 0, "step {step}");
        assert!(!view.has_prev_page && !view.has_next_page, "step {step}");
    }
}

/// What a run reached, so a test can show the random keys covered the interesting states.
#[derive(Default, Debug)]
struct Reached {
    commits: usize,
    later_pages: usize,
    longest_preedit: usize,
    /// Steps after which the buffer held a tone digit, and after which digits picked rows.
    toned: usize,
    choosing: usize,
}

fn run(engine: &mut dyn Convert, seed: u64, steps: usize) -> Reached {
    let mut rng = Rng(seed);
    let mut session = Session::new();
    let mut reached = Reached::default();
    for step in 0..steps {
        match rng.below(100) {
            0 => session.reset(),
            1..=3 => {
                let committed = session.select(rng.below(PAGE_SIZE + 2), engine);
                if let Some(text) = committed {
                    assert!(!text.is_empty(), "step {step}: empty commit");
                    reached.commits += 1;
                }
            }
            _ => {
                let key = random_key(&mut rng);
                let result = session.handle_key(key, engine);
                if let Some(text) = &result.commit {
                    assert!(!text.is_empty(), "step {step}: empty commit for {key:?}");
                    reached.commits += 1;
                }
            }
        }
        check(&session, step);
        let view = session.view();
        reached.later_pages += usize::from(view.has_prev_page);
        reached.longest_preedit = reached.longest_preedit.max(view.preedit.len());
        reached.toned += usize::from(view.preedit.bytes().any(|byte| byte.is_ascii_digit()));
        reached.choosing += usize::from(session.is_choosing());
    }
    reached
}

#[test]
fn random_keys_against_the_toy_engine() {
    let reached = run(&mut ToyEngine::new(), 0x9E37_79B9_7F4A_7C15, 25_000);
    assert!(reached.commits > 1_000, "{reached:?}");
    assert!(reached.toned > 100, "{reached:?}");
    assert!(reached.choosing > 100, "{reached:?}");
}

#[test]
fn random_keys_against_an_engine_with_many_pages() {
    let reached = run(&mut Many, 0xD1B5_4A32_D192_ED03, 25_000);
    assert!(reached.commits > 1_000, "{reached:?}");
    assert!(reached.later_pages > 100, "{reached:?}");
    assert!(reached.longest_preedit >= 10, "{reached:?}");
    assert!(reached.toned > 100, "{reached:?}");
    assert!(reached.choosing > 100, "{reached:?}");
}
