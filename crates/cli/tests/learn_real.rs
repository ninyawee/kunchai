//! Picks on the real lexicon: every row on the first page of every piece of `eval/gold.tsv`,
//! picked twice through a session by its digit, with no word before.
//!
//! It builds the lexicon from `data/sources` for itself, as `gates_real.rs` does, so it needs
//! no file made beforehand. Run with `--nocapture` to see the counts.

use kunchai_cli::eval;
use kunchai_core::convert::{Candidate, Conversion, Convert};
use kunchai_core::engine::Engine;
use kunchai_core::session::{Key, Session};
use kunchai_lexgen::{Settings, write_lexicon};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// The real lexicon, built once for this test run from the committed snapshots.
fn lexicon_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("learn-lexicon.bin");
        let sources = repo("data/sources");
        write_lexicon(
            &sources.to_string_lossy(),
            &out.to_string_lossy(),
            &Settings::default(),
        )
        .unwrap_or_else(|why| {
            panic!("CAUSE: the lexicon could not be built from data/sources: {why}")
        });
        std::fs::read(&out).expect("the lexicon just built is readable")
    })
}

fn engine() -> Engine {
    Engine::new(lexicon_bytes()).expect("the lexicon loads")
}

/// Every space-separated piece of the typed column of `eval/gold.tsv`, once each.
fn gold_pieces() -> Vec<String> {
    let cases = eval::load(&repo("eval/gold.tsv")).expect("eval/gold.tsv loads");
    let mut pieces: Vec<String> = (cases.iter())
        .flat_map(|case| {
            case.latin
                .split(' ')
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|piece| {
            !piece.is_empty()
                && (piece.bytes()).all(|byte| byte.is_ascii_alphabetic() || byte == b'\'')
        })
        .collect();
    pieces.sort();
    pieces.dedup();
    // The header line, `latin	thai	tags`, is not a piece.
    assert!(
        !pieces.iter().any(|piece| piece == "latin"),
        "the header was read as a piece"
    );
    pieces
}

fn type_in(session: &mut Session, engine: &mut Engine, latin: &str) {
    for c in latin.chars() {
        session.handle_key(Key::Char(c), engine);
    }
}

/// Commits the row with this text by its digit, turning pages until it is found. Returns
/// whether it was found.
fn pick_by_digit(session: &mut Session, engine: &mut Engine, text: &str) -> bool {
    loop {
        let view = session.view();
        if let Some(at) = (view.rows.iter()).position(|row| row.text == text && !row.raw) {
            let digit = char::from(b'1' + at as u8);
            let result = session.handle_key(Key::Char(digit), engine);
            assert_eq!(result.commit.as_deref(), Some(text));
            return true;
        }
        if !view.has_next_page {
            return false;
        }
        session.handle_key(Key::PageDown, engine);
    }
}

/// The buffer's letters in lower case, and the letter offsets at which a word of `reading`
/// starts or ends.
fn boundaries(latin: &str, reading: &Candidate) -> (String, Vec<usize>) {
    let letters_before = |byte: usize| {
        (latin.as_bytes()[..byte.min(latin.len())].iter())
            .filter(|b| b.is_ascii_alphabetic())
            .count()
    };
    let mut at: Vec<usize> = (reading.words.iter())
        .flat_map(|word| {
            [
                letters_before(word.latin.start),
                letters_before(word.latin.end),
            ]
        })
        .collect();
    at.sort_unstable();
    at.dedup();
    let letters = (latin.chars())
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (letters, at)
}

/// Whether `spelling` lies in the letters at word boundaries of the reading on both sides.
fn at_a_boundary(letters: &str, at: &[usize], spelling: &str) -> bool {
    (letters.match_indices(spelling))
        .any(|(start, _)| at.contains(&start) && at.contains(&(start + spelling.len())))
}

/// What a pick was of: a one-word reading of the whole buffer, a reading of several words, or
/// one word at the start of the buffer.
const KINDS: [&str; 3] = [
    "whole buffer, one word",
    "whole buffer, several words",
    "start of the buffer",
];

#[derive(Default)]
struct Outcome {
    /// Rows picked, of each kind.
    picked: [usize; 3],
    /// Rows of the whole buffer that are not first after two picks.
    whole_late: Vec<String>,
    /// Start rows whose word does not begin the first row after two picks.
    start_late: Vec<String>,
    /// Start rows that are not the first row of their own letters typed alone.
    start_not_own: Vec<String>,
    /// Other pieces whose first row changed, by the kind of pick.
    moved: [usize; 3],
    /// Of those, the ones whose first reading holds no taught spelling at its own word
    /// boundaries, by the kind of pick, and some of them.
    inside: [usize; 3],
    inside_lines: Vec<String>,
    /// Rows after whose first pick the first row is neither the old first row nor the row.
    third: Vec<String>,
}

impl Outcome {
    fn add(&mut self, other: Outcome) {
        for kind in 0..3 {
            self.picked[kind] += other.picked[kind];
            self.moved[kind] += other.moved[kind];
            self.inside[kind] += other.inside[kind];
        }
        self.whole_late.extend(other.whole_late);
        self.start_late.extend(other.start_late);
        self.start_not_own.extend(other.start_not_own);
        self.inside_lines.extend(other.inside_lines);
        self.third.extend(other.third);
    }
}

/// Starts afresh and, with `prev`, types it and accepts its first row, so that the next
/// buffer follows that word.
fn start_after(session: &mut Session, engine: &mut Engine, prev: Option<&str>) {
    session.reset();
    if let Some(prev) = prev {
        type_in(session, engine, prev);
        session.handle_key(Key::Space, engine);
        assert!(!session.is_composing());
    }
}

fn run(
    pieces: &[String],
    base: &[Conversion],
    prev: Option<&str>,
    scenarios: &[(usize, String)],
) -> Outcome {
    let mut engine = engine();
    let mut session = Session::new();
    start_after(&mut session, &mut engine, prev);
    let left = session.left_context().clone();
    let mut outcome = Outcome::default();
    for (index, text) in scenarios {
        let piece = &pieces[*index];
        let fresh = &base[*index];
        engine.import_memory("");
        for round in 0..2 {
            start_after(&mut session, &mut engine, prev);
            type_in(&mut session, &mut engine, piece);
            let first = session.view().rows[0].text.clone();
            let was = fresh.full.first().map(|was| was.text.as_str());
            if round == 1 && first != *text && was.is_some_and(|was| was != first) {
                outcome.third.push(format!("{piece} {text}: {first}"));
            }
            if first == *text {
                break;
            }
            assert!(
                pick_by_digit(&mut session, &mut engine, text),
                "{piece}: {text}"
            );
        }
        session.reset();
        let now = engine.convert(piece, &left);
        let first = now.full.first();
        let kind = match fresh.full.iter().find(|row| row.text == *text) {
            Some(row) => {
                if first.is_none_or(|first| first.text != *text) {
                    outcome.whole_late.push(format!("{piece} {text}"));
                }
                usize::from(row.words.len() > 1)
            }
            None => {
                let row =
                    (fresh.prefix.iter().find(|row| row.text == *text)).unwrap_or_else(|| {
                        panic!("{piece}: {text} is neither a whole nor a start row")
                    });
                let word = &row.words[0];
                if first.is_none_or(|first| first.words.first() != Some(word)) {
                    outcome.start_late.push(format!("{piece} {text}"));
                }
                // A word that begins the first row already teaches nothing.
                let taught =
                    (fresh.full.first()).is_none_or(|first| first.words.first() != Some(word));
                let own = engine.convert(&piece[word.latin.clone()], &left);
                // With no word before, the first row; after one, the first one-word row.
                let alone = (own.full.iter())
                    .find(|row| prev.is_none() || row.words.len() == 1 || row.text == word.text);
                if taught && alone.is_none_or(|first| first.text != word.text) {
                    outcome.start_not_own.push(format!("{piece} {text}"));
                }
                2
            }
        };
        outcome.picked[kind] += 1;
        let memory = engine.export_memory();
        let spellings: Vec<&str> = (memory.lines())
            .filter_map(|line| line.split('\t').next())
            .collect();
        for (other, was) in pieces.iter().zip(base) {
            let lower = other.to_ascii_lowercase().replace('\'', "");
            if other == piece || !spellings.iter().any(|spelling| lower.contains(spelling)) {
                continue;
            }
            let now = engine.convert(other, &left);
            let (Some(old), Some(new)) = (was.full.first(), now.full.first()) else {
                continue;
            };
            if old.text == new.text {
                continue;
            }
            outcome.moved[kind] += 1;
            let (letters, at) = boundaries(other, old);
            if !spellings
                .iter()
                .any(|spelling| at_a_boundary(&letters, &at, spelling))
            {
                outcome.inside[kind] += 1;
                outcome.inside_lines.push(format!(
                    "{}: {piece} {text} moved {other} from {} to {}",
                    KINDS[kind], old.text, new.text
                ));
            }
        }
    }
    outcome
}

/// Picks every row of the first page of every gold piece but the first row and the Latin
/// row twice, each time on an empty memory, with `prev` typed and accepted before.
fn measure(prev: Option<&str>) -> Outcome {
    let pieces = gold_pieces();
    assert!(pieces.len() > 1000, "{} pieces", pieces.len());
    let mut engine = engine();
    let mut session = Session::new();
    start_after(&mut session, &mut engine, prev);
    let left = session.left_context().clone();
    let base: Vec<Conversion> = pieces
        .iter()
        .map(|piece| engine.convert(piece, &left))
        .collect();
    let mut scenarios = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        start_after(&mut session, &mut engine, prev);
        type_in(&mut session, &mut engine, piece);
        for row in session.view().rows.iter().skip(1).filter(|row| !row.raw) {
            scenarios.push((index, row.text.clone()));
        }
    }
    let threads = thread::available_parallelism()
        .map_or(4, usize::from)
        .min(16);
    let chunk = scenarios.len().div_ceil(threads);
    let parts: Vec<Outcome> = thread::scope(|scope| {
        let handles: Vec<_> = (scenarios.chunks(chunk))
            .map(|part| scope.spawn(|| run(&pieces, &base, prev, part)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });
    let mut all = Outcome::default();
    for part in parts {
        all.add(part);
    }
    all
}

fn report(prev: Option<&str>, outcome: &Outcome) {
    let some = |lines: &[String]| lines[..lines.len().min(40)].join("\n    ");
    eprintln!("after {prev:?}:");
    for (kind, name) in KINDS.iter().enumerate() {
        eprintln!(
            "  {name}: picked {}, other pieces moved {}, of them with the letters inside a word {}",
            outcome.picked[kind], outcome.moved[kind], outcome.inside[kind]
        );
    }
    eprintln!(
        "  whole rows not first: {}\n    {}",
        outcome.whole_late.len(),
        some(&outcome.whole_late)
    );
    eprintln!(
        "  start rows not leading: {}\n    {}",
        outcome.start_late.len(),
        some(&outcome.start_late)
    );
    eprintln!(
        "  start rows not first for their own letters: {}\n    {}",
        outcome.start_not_own.len(),
        some(&outcome.start_not_own)
    );
    eprintln!(
        "  after one pick, a third text first: {}\n    {}",
        outcome.third.len(),
        some(&outcome.third)
    );
    eprintln!(
        "  moved with the letters inside a word:\n    {}",
        some(&outcome.inside_lines)
    );
}

/// Docs/spec.md, "Decoder": a row of the whole buffer is first after at most two picks; a
/// word picked from the start of the buffer is first for its own letters; and a pick moves
/// little else. Measured with no word before on 2026-12-18 (see the pull request): 4,086
/// whole rows all first, 875 start rows all first for their letters, and 395 other pieces
/// moved whose first reading held the taught letters inside a word, against about 2,170
/// before start rows were limited to their own letters. A first pick put a third text first after
/// 20 picks before, and after none now.
#[test]
fn a_first_page_row_picked_twice_is_first_where_it_was_taught_and_moves_little_else() {
    let outcome = measure(None);
    report(None, &outcome);
    assert!(outcome.picked[0] + outcome.picked[1] > 4000 && outcome.picked[2] > 800);
    assert!(
        outcome.whole_late.is_empty(),
        "CAUSE: {} rows of the whole buffer are not first after two picks",
        outcome.whole_late.len()
    );
    assert!(
        outcome.start_not_own.is_empty(),
        "CAUSE: {} words picked twice from the start of a buffer are not first for their own letters",
        outcome.start_not_own.len()
    );
    assert!(
        outcome.third.is_empty(),
        "CAUSE: after {} first picks the first row is a text neither shown first nor picked",
        outcome.third.len()
    );
    // Start rows: what they moved in other pieces with their letters inside a word.
    assert!(
        outcome.inside[2] <= INSIDE_AFTER_START,
        "CAUSE: start rows moved {} pieces",
        outcome.inside[2]
    );
    let inside: usize = outcome.inside.iter().sum();
    assert!(
        inside <= INSIDE_ALL,
        "CAUSE: picks moved {inside} pieces with the letters inside a word"
    );
}

/// Ratchets on the counts above, as measured.
const INSIDE_AFTER_START: usize = 18;
const INSIDE_ALL: usize = 395;

/// The same after ไป, for the report: `--ignored --nocapture`. Words picked from the start
/// of the buffer that begin no reading of it have no lift and so are not first for their
/// letters after a word; nor is a word whose buffer it led with less lift than that.
#[test]
#[ignore = "a measurement: run by hand"]
fn the_same_after_a_word() {
    let outcome = measure(Some("pai"));
    report(Some("pai"), &outcome);
}
