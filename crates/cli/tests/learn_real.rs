//! Picks on the real lexicon: every row on the first page of every piece of `eval/gold.tsv`,
//! picked twice through a session by its digit, with no word before.
//!
//! It builds the lexicon from `data/sources` for itself, as `gates_real.rs` does, so it needs
//! no file made beforehand. Run with `--nocapture` to see the counts.

use kunchai_cli::eval;
use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::decode::Weights;
use kunchai_core::engine::Engine;
use kunchai_core::session::{self, Key, Session};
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
/// whether it was found. A digit picks a row only once the highlight has moved, so on the
/// first page it is moved away and back.
fn pick_by_digit(session: &mut Session, engine: &mut Engine, text: &str) -> bool {
    loop {
        let view = session.view();
        if let Some(at) = (view.rows.iter()).position(|row| row.text == text && !row.raw) {
            if !session.is_choosing() {
                session.handle_key(Key::Down, engine);
                session.handle_key(Key::Up, engine);
            }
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

/// What a pick was of: a one-word reading of the whole buffer, a reading of several words,
/// one word at the start of the buffer, or a completion (a reading whose last word is not
/// typed to its end).
const KINDS: [&str; 4] = [
    "whole buffer, one word",
    "whole buffer, several words",
    "start of the buffer",
    "completion",
];

#[derive(Default)]
struct Outcome {
    /// Rows picked, of each kind.
    picked: [usize; 4],
    /// Rows of the whole buffer that are not first after two picks.
    whole_late: Vec<String>,
    /// Completions that are not the first row after two picks.
    completion_late: Vec<String>,
    /// Start rows whose word does not begin the first row after two picks.
    start_late: Vec<String>,
    /// Start rows that are not the first row of their own letters typed alone.
    start_not_own: Vec<String>,
    /// Other pieces whose first row changed, by the kind of pick.
    moved: [usize; 4],
    /// Of those, the ones whose first reading holds no taught spelling at its own word
    /// boundaries, by the kind of pick, and some of them.
    inside: [usize; 4],
    inside_lines: Vec<String>,
    /// Rows after whose first pick the first row is neither the old first row nor the row.
    third: Vec<String>,
}

impl Outcome {
    fn add(&mut self, other: Outcome) {
        for kind in 0..KINDS.len() {
            self.picked[kind] += other.picked[kind];
            self.moved[kind] += other.moved[kind];
            self.inside[kind] += other.inside[kind];
        }
        self.whole_late.extend(other.whole_late);
        self.completion_late.extend(other.completion_late);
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
        let completion = fresh.completions.iter().any(|row| row.text == *text);
        let kind = match fresh.full.iter().find(|row| row.text == *text) {
            Some(row) => {
                if first.is_none_or(|first| first.text != *text) {
                    outcome.whole_late.push(format!("{piece} {text}"));
                }
                usize::from(row.words.len() > 1)
            }
            None if completion => {
                let (rows, _) = session::rows(piece, now.clone());
                if rows[0].text != *text {
                    outcome.completion_late.push(format!("{piece} {text}"));
                }
                3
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
        "  completions not first: {}\n    {}",
        outcome.completion_late.len(),
        some(&outcome.completion_late)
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
/// 20 picks before, and after none now. With completions on the first page (2026-12-18):
/// 3,460 whole rows and 686 completions, all first after two picks, 818 start rows all first
/// for their letters, and 288 pieces moved with the letters inside a word. With completions
/// dearer and their picks kept apart from readings (2026-12-18): 3,647 whole rows and 499
/// completions, all first after two picks, 818 start rows all first for their letters, and
/// 305 pieces moved with the letters inside a word (more whole rows are on the first page).
#[test]
fn a_first_page_row_picked_twice_is_first_where_it_was_taught_and_moves_little_else() {
    let outcome = measure(None);
    report(None, &outcome);
    assert!(outcome.picked[0] + outcome.picked[1] > 3000 && outcome.picked[2] > 700);
    assert!(
        outcome.picked[3] > 400,
        "{} completions picked",
        outcome.picked[3]
    );
    assert!(
        outcome.whole_late.is_empty(),
        "CAUSE: {} rows of the whole buffer are not first after two picks",
        outcome.whole_late.len()
    );
    assert!(
        outcome.completion_late.is_empty(),
        "CAUSE: {} completions are not the first row after two picks",
        outcome.completion_late.len()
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
const INSIDE_ALL: usize = 305;

/// The same after ไป, for the report: `--ignored --nocapture`. Words picked from the start
/// of the buffer that begin no reading of it have no lift and so are not first for their
/// letters after a word; nor is a word whose buffer it led with less lift than that.
#[test]
#[ignore = "a measurement: run by hand"]
fn the_same_after_a_word() {
    let outcome = measure(Some("pai"));
    report(Some("pai"), &outcome);
}

/// The rows a session shows for `latin` after `left`, the raw Latin row left out.
fn shown(engine: &Engine, latin: &str, left: &LeftContext) -> Vec<String> {
    let (rows, raw_at) = session::rows(latin, engine.convert(latin, left));
    (rows.into_iter().enumerate())
        .filter(|(at, _)| *at != raw_at)
        .map(|(_, row)| row.text)
        .collect()
}

/// Docs/spec.md, "Learning": a completion picked once leads the other completions of that
/// buffer after that word, with the first row as it was; picked twice, it is the first row,
/// even though a reading spells every letter; and the memory that says so is read back.
#[test]
fn a_completion_picked_once_leads_the_completions_and_picked_twice_is_first() {
    for prev in [None, Some("pai")] {
        let mut engine = engine();
        let mut session = Session::new();
        start_after(&mut session, &mut engine, prev);
        let left = session.left_context().clone();
        let (latin, first, want) = ("sawas", "สวัสดิ์", "สวัสดิการ");
        let before = engine.convert(latin, &left);
        assert_eq!(before.full[0].text, first, "after {prev:?}");
        assert_ne!(before.completions[0].text, want, "after {prev:?}");

        type_in(&mut session, &mut engine, latin);
        assert!(pick_by_digit(&mut session, &mut engine, want));
        let once = engine.convert(latin, &left);
        assert_eq!(once.completions[0].text, want, "CAUSE: after {prev:?}");
        assert_eq!(
            shown(&engine, latin, &left)[0],
            first,
            "CAUSE: one pick put the completion first after {prev:?}"
        );

        start_after(&mut session, &mut engine, prev);
        type_in(&mut session, &mut engine, latin);
        assert!(pick_by_digit(&mut session, &mut engine, want));
        assert_eq!(
            shown(&engine, latin, &left)[0],
            want,
            "CAUSE: two picks did not put the completion first after {prev:?}"
        );
        // The full readings are what they were.
        assert_eq!(engine.convert(latin, &left).full, before.full);

        let memory = engine.export_memory();
        assert!(memory.lines().all(|line| line.split('\t').count() == 6));
        let mut restored = Engine::new(lexicon_bytes()).expect("the lexicon loads");
        restored.import_memory(&memory);
        assert_eq!(shown(&restored, latin, &left)[0], want, "after {prev:?}");

        // Picking the old first row once over it puts that back first.
        start_after(&mut session, &mut engine, prev);
        type_in(&mut session, &mut engine, latin);
        assert!(pick_by_digit(&mut session, &mut engine, first));
        assert_eq!(
            shown(&engine, latin, &left)[0],
            first,
            "CAUSE: a pick over a completion put first did not undo it after {prev:?}"
        );
    }
}

/// The engine with completions turned off.
fn engine_without_completions() -> Engine {
    let weights = Weights {
        complete_cost: f32::INFINITY,
        ..Weights::default()
    };
    Engine::with_weights(lexicon_bytes(), weights).expect("the lexicon loads")
}

/// Types `latin` after `prev` and commits the row with this text.
fn pick_after(engine: &mut Engine, prev: Option<&str>, latin: &str, text: &str) {
    let mut session = Session::new();
    start_after(&mut session, engine, prev);
    type_in(&mut session, engine, latin);
    assert!(
        pick_by_digit(&mut session, engine, text),
        "`{latin}` after {prev:?} does not offer {text}"
    );
}

fn left_after(engine: &mut Engine, prev: Option<&str>) -> LeftContext {
    let mut session = Session::new();
    start_after(&mut session, engine, prev);
    session.left_context().clone()
}

/// Docs/spec.md, "Learning": an entry whose letters spell its word to the end is a pick of
/// an ordinary reading. Picked twice, such a word never puts a completion first, in the
/// buffer it was picked in or in a longer one: with completions on, the first row of every
/// longer buffer is the first reading it has with them off, and both engines remember the
/// same.
#[test]
fn readings_picked_twice_never_put_a_completion_first() {
    let left = LeftContext::default();
    let mut on = engine();
    let mut off = engine_without_completions();
    let mut tried = 0;
    for piece in gold_pieces() {
        on.import_memory("");
        off.import_memory("");
        let conversion = off.convert(&piece, &left);
        let Some(best) = conversion.full.first().filter(|best| best.words.len() > 1) else {
            continue;
        };
        let last = best.words.last().expect("several words");
        let letters = piece[last.latin.clone()].to_string();
        let alone = off.convert(&letters, &left);
        let Some(other) = alone.full.get(1) else {
            continue;
        };
        for engine in [&mut on, &mut off] {
            for _ in 0..2 {
                pick_after(engine, None, &letters, &other.text);
            }
        }
        assert_eq!(on.export_memory(), off.export_memory(), "{piece}");
        tried += 1;
        for latin in [letters.as_str(), piece.as_str()] {
            let with = on.convert(latin, &left);
            let without = off.convert(latin, &left);
            assert!(
                !with.completion_first,
                "CAUSE: {} picked twice for `{letters}` put the completion {:?} first in `{latin}`",
                other.text,
                with.completions.first().map(|row| &row.text)
            );
            assert_eq!(
                with.first().map(|row| &row.text),
                without.full.first().map(|row| &row.text),
                "`{latin}` after {} was picked for `{letters}`",
                other.text
            );
        }
    }
    assert!(tried > 300, "{tried} pieces tried");
}

/// Docs/spec.md, "Learning": a completion picked twice is first only for the same letters
/// after the same word. Picked with no word before, it is not first after another word or
/// in a longer buffer, and where it is first, one pick of the reading that led puts that
/// reading back.
#[test]
fn a_completion_settled_with_no_word_before_is_first_only_there() {
    let mut engine = engine();
    for _ in 0..2 {
        pick_after(&mut engine, None, "sawas", "สวัสดี");
    }
    let none = left_after(&mut engine, None);
    assert_eq!(shown(&engine, "sawas", &none)[0], "สวัสดี");
    let pai = left_after(&mut engine, Some("pai"));
    assert_eq!(
        shown(&engine, "sawas", &pai)[0],
        "สวัสดิ์",
        "CAUSE: a completion settled with no word before is first after ไป"
    );
    // After ไป the reading leads with no pick at all, and picks of it there teach nothing
    // that touches the entry with no word before.
    assert!(!engine.convert("sawas", &pai).completion_first);

    let mut engine = self::engine();
    let before = engine.convert("chanko", &none);
    for _ in 0..2 {
        pick_after(&mut engine, None, "ko", "ของ");
    }
    assert_eq!(shown(&engine, "ko", &none)[0], "ของ");
    for (latin, prev) in [("chanko", None), ("ko", Some("chan")), ("paiko", None)] {
        let left = left_after(&mut engine, prev);
        let now = engine.convert(latin, &left);
        assert!(
            !now.completion_first,
            "CAUSE: ของ settled on `ko` alone leads `{latin}` after {prev:?}"
        );
    }
    assert_eq!(shown(&engine, "chanko", &none)[0], before.full[0].text);

    // Undone where it was settled: the reading that led, picked once, leads again.
    pick_after(&mut engine, None, "ko", "ก็");
    assert_eq!(shown(&engine, "ko", &none)[0], "ก็");
    assert!(!engine.convert("ko", &none).completion_first);
}

/// Docs/spec.md, "Learning": a completion picked over a reading that spells every letter
/// does not replace it. The user's favourite for those letters stays, and stays first; the
/// completion leads the other completions after one pick.
#[test]
fn a_completion_pick_keeps_the_favourite_reading() {
    let mut engine = engine();
    let none = left_after(&mut engine, None);
    for _ in 0..2 {
        pick_after(&mut engine, None, "ko", "ขอ");
    }
    assert_eq!(shown(&engine, "ko", &none)[0], "ขอ");
    let before = engine.convert("ko", &none);
    let want = (before.completions.iter())
        .map(|row| row.text.clone())
        .nth(2)
        .expect("three completions");
    pick_after(&mut engine, None, "ko", &want);
    let after = engine.convert("ko", &none);
    assert_eq!(
        after.full, before.full,
        "CAUSE: a completion pick changed the readings"
    );
    assert_eq!(shown(&engine, "ko", &none)[0], "ขอ");
    assert_eq!(
        after.completions[0].text, want,
        "CAUSE: one pick did not put the completion ahead of the others"
    );
    assert!(engine.export_memory().contains("ko\t\tขอ\t2\t"));

    // After a word: the favourite is still put first there.
    let mut engine = self::engine();
    for _ in 0..2 {
        pick_after(&mut engine, None, "ab", "อับ");
    }
    let pai = left_after(&mut engine, Some("pai"));
    assert_eq!(shown(&engine, "ab", &pai)[0], "อับ");
    let completion = (engine.convert("ab", &pai).completions.first())
        .map(|row| row.text.clone())
        .expect("a completion");
    let full = engine.convert("ab", &pai).full;
    pick_after(&mut engine, Some("pai"), "ab", &completion);
    assert_eq!(
        engine.convert("ab", &pai).full,
        full,
        "CAUSE: picking {completion} after ไป changed the readings of `ab` there"
    );
    assert_eq!(shown(&engine, "ab", &pai)[0], "อับ");
}

/// Docs/spec.md, "Learning": with no reading of every letter the completions lead, and one
/// pick of another completion puts it first.
#[test]
fn with_no_reading_one_pick_puts_a_completion_first() {
    let mut engine = engine();
    let none = left_after(&mut engine, None);
    let rows = shown(&engine, "sawasd", &none);
    assert_eq!(rows[0], "สวัสดี");
    let want = rows[1].clone();
    pick_after(&mut engine, None, "sawasd", &want);
    assert_eq!(
        shown(&engine, "sawasd", &none)[0],
        want,
        "CAUSE: one pick did not put {want} first"
    );
}

/// Docs/spec.md, "Display": a completion picked twice is followed by the reading it was put
/// before.
#[test]
fn a_settled_completion_is_followed_by_the_reading_that_led() {
    let mut engine = engine();
    let none = left_after(&mut engine, None);
    for (latin, want) in [("sabaid", "สบายดี"), ("kobku", "ครอบครัว")] {
        let led = engine.convert(latin, &none).full[0].text.clone();
        for _ in 0..2 {
            pick_after(&mut engine, None, latin, want);
        }
        assert_eq!(shown(&engine, latin, &none)[..2], [want.to_string(), led]);
    }
}

/// Docs/spec.md, "Learning": of a completion only the word it completes is remembered. The
/// words before it spell their letters in full, so an entry for one would change the
/// readings of those letters in other buffers; picked twice, a completion of several words
/// leaves the readings of its buffer, and the rows of another buffer that begins with the
/// same letters, as they were.
#[test]
fn a_completion_of_several_words_teaches_only_the_word_it_completes() {
    let mut engine = engine();
    let pai = left_after(&mut engine, Some("pai"));
    let before = engine.convert("chanthabu", &pai);
    let completion = (before.completions.iter())
        .find(|row| row.words.len() == 2)
        .expect("a completion of two words");
    assert_eq!(completion.words.len(), 2, "{}", completion.text);
    let text = completion.text.clone();
    let (first_word, completed) = (
        completion.words[0].text.clone(),
        completion.words[1].text.clone(),
    );
    let elsewhere = shown(&engine, "chanpai", &pai);
    for _ in 0..2 {
        pick_after(&mut engine, Some("pai"), "chanthabu", &text);
    }
    let memory = engine.export_memory();
    assert_eq!(
        memory.lines().count(),
        1,
        "CAUSE: picking {text} twice remembered more than the word it completes: {memory}"
    );
    assert!(
        memory.contains(&format!("\t{first_word}\t{completed}\t")),
        "CAUSE: the entry is not {completed} after {first_word}: {memory}"
    );
    assert_eq!(
        engine.convert("chanthabu", &pai).full,
        before.full,
        "CAUSE: picking the completion {text} changed the readings of its buffer"
    );
    assert_eq!(
        shown(&engine, "chanpai", &pai),
        elsewhere,
        "CAUSE: picking the completion {text} changed the rows of `chanpai`"
    );
    assert_eq!(shown(&engine, "chanthabu", &pai)[0], text);
}

/// Docs/spec.md, "Learning": the favourite reading steps back where the user picked another
/// word for the same letters after the same word. Whether an entry is such a pick, and not a
/// completion's, is asked of the letters: an apostrophe in the buffer, which forbids that
/// word here, does not turn the entry into a completion's and bring the favourite back.
#[test]
fn an_apostrophe_does_not_make_a_reading_entry_a_completion_entry() {
    let mut engine = engine();
    for _ in 0..2 {
        pick_after(&mut engine, None, "kanglang", "แข็งแรง");
    }
    pick_after(&mut engine, Some("pai"), "kanglang", "กลั่นแกล้ง");
    let none = left_after(&mut engine, None);
    let pai = left_after(&mut engine, Some("pai"));
    assert_eq!(shown(&engine, "kang'lang", &none)[0], "แข็งแรง");
    assert_ne!(
        shown(&engine, "kang'lang", &pai)[0],
        "แข็งแรง",
        "CAUSE: after ไป, where another word was picked for these letters, the favourite leads"
    );
}
