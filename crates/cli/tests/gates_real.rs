//! The spec's gates on the real lexicon (docs/spec.md, "Evaluation"): the lexicon built from
//! `data/sources` against `eval/gold.tsv`.
//!
//! Besides the spec's thresholds, two ratchets sit one point under what was measured when
//! they were set, so a change that loses ranking quality fails here and has to say why. The
//! `user` cases that are not first must be exactly the ones `kunchai_cli::eval` lists.

use kunchai_cli::eval::{self, MUST_FIRST_PERCENT, MUST_TOP3_PERCENT, USER_NOT_MET_YET};
use kunchai_cli::run_gates;
use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::engine::Engine;
use kunchai_core::memory::UserMemory;
use kunchai_core::session::{self, Key, PAGE_SIZE, Session};
use kunchai_lexgen::{Settings, write_lexicon};
use std::path::PathBuf;
use std::sync::OnceLock;

/// `must` cases first, measured at 95.0% (1054 of 1110) when this was set, with each first
/// piece converted as a session converts it: with no word known before it.
const MUST_FIRST_RATCHET: f64 = 94.0;

/// `must` cases in the first three, measured at 99.7% (1107 of 1110) when this was set.
const MUST_TOP3_RATCHET: f64 = 98.7;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// The real lexicon, built once for this test run from the committed snapshots, so the gates
/// need no file made beforehand and always measure the sources as they are.
fn lexicon_path() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gates-lexicon.bin");
            let sources = repo("data/sources");
            write_lexicon(
                &sources.to_string_lossy(),
                &out.to_string_lossy(),
                &Settings::default(),
            )
            .unwrap_or_else(|why| {
                panic!("CAUSE: the lexicon could not be built from data/sources: {why}")
            });
            out
        })
        .clone()
}

#[test]
fn the_real_lexicon_meets_the_spec_gates_and_the_ratchets() {
    let gates = run_gates(&lexicon_path(), &repo("eval/gold.tsv"))
        .unwrap_or_else(|why| panic!("CAUSE: the gates could not be run: {why}"));
    let must = gates.must;
    let first = must.first_percent().expect("the set has must cases");
    let top3 = must.top3_percent().expect("the set has must cases");
    assert!(
        gates.must_first_met(),
        "CAUSE: must first {first:.1}% is under the spec's {MUST_FIRST_PERCENT}%"
    );
    assert!(
        gates.must_top3_met(),
        "CAUSE: must in the first three {top3:.1}% is under the spec's {MUST_TOP3_PERCENT}%"
    );
    assert!(
        first >= MUST_FIRST_RATCHET,
        "CAUSE: must first fell to {first:.1}% ({} of {}), under the ratchet of {MUST_FIRST_RATCHET}%",
        must.first,
        must.cases
    );
    assert!(
        top3 >= MUST_TOP3_RATCHET,
        "CAUSE: must in the first three fell to {top3:.1}% ({} of {}), under the ratchet of {MUST_TOP3_RATCHET}%",
        must.top3,
        must.cases
    );
}

#[test]
fn the_user_cases_not_first_are_exactly_the_listed_ones() {
    let gates = run_gates(&lexicon_path(), &repo("eval/gold.tsv"))
        .unwrap_or_else(|why| panic!("CAUSE: the gates could not be run: {why}"));
    let mut excused = gates.user_excused.clone();
    excused.sort();
    let mut listed: Vec<&str> = USER_NOT_MET_YET.iter().map(|(latin, _)| *latin).collect();
    listed.sort();
    assert_eq!(excused, listed, "the not-met list and the engine disagree");
    assert!(gates.met(), "{}", gates.causes.join("\n"));
}

/// The completion measure (docs/spec.md, "Evaluation"), as measured on 2026-12-18 with the
/// default weights, for cases typed one, two and three letters short: percent of cases whose
/// text is the first row, in the first three rows, on the first page. Each ratchet is one
/// point under.
const COMPLETION_MEASURED: [[f64; 3]; 3] =
    [[9.7, 68.1, 73.4], [22.0, 56.4, 60.0], [8.6, 28.1, 33.9]];

/// Readings that spell every letter and that completions push out of the first three rows,
/// as measured on 2026-12-18: of the gold pieces typed in full, and of every buffer of two
/// and three letters. Each ratchet is one point over, as a percentage of the readings that
/// were in the first three rows.
const PUSHED_MEASURED: [f64; 2] = [4.8, 10.5];

#[test]
fn completions_hold_their_measure_and_push_no_wanted_text_out_of_the_first_three_rows() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let cases = eval::load(&repo("eval/gold.tsv")).unwrap_or_else(|why| panic!("CAUSE: {why}"));
    let measure = eval::measure_completions(&engine, &cases);
    for (cut, ((with, _), measured)) in measure.cut.iter().zip(COMPLETION_MEASURED).enumerate() {
        let percent = |part: usize| part as f64 * 100.0 / with.cases as f64;
        let got = [percent(with.first), percent(with.top3), percent(with.page)];
        for (what, (got, measured)) in ["first row", "first 3 rows", "first page"]
            .iter()
            .zip(got.into_iter().zip(measured))
        {
            assert!(
                got >= measured - 1.0,
                "CAUSE: typed {} letter(s) short, the text is on the {what} {got:.1}% of the time, under the ratchet of {:.1}%",
                cut + 1,
                measured - 1.0
            );
        }
    }
    let lost: Vec<String> = (measure.lost.iter())
        .map(|case| format!("{} {}", case.latin, case.thai))
        .collect();
    assert!(
        lost.is_empty(),
        "CAUSE: completions push these out of the first three rows: {}",
        lost.join(", ")
    );
    for (what, pushed, measured) in [
        ("gold pieces", measure.pushed_gold, PUSHED_MEASURED[0]),
        (
            "2- and 3-letter buffers",
            measure.pushed_short,
            PUSHED_MEASURED[1],
        ),
    ] {
        let got = pushed.out_of_top3 as f64 * 100.0 / pushed.top3 as f64;
        assert!(
            got <= measured + 1.0,
            "CAUSE: completions push {got:.1}% of the readings of {what} out of the first three rows, over the ratchet of {:.1}%",
            measured + 1.0
        );
        assert_eq!(
            pushed.past_page_two, 0,
            "CAUSE: completions push readings of {what} from the first page past the second"
        );
    }
}

/// The tone measure (docs/spec.md, "Evaluation"), as measured on 2026-12-18 (`tone_cost` 7) with the default
/// weights, over the one-piece cases: percent of tries whose text is the first row, in the
/// first three rows, on the first page; with every tone typed, with the last tone only, and
/// with one tone wrong. Each ratchet is one point under.
const TONES_MEASURED: [[f64; 3]; 3] = [[97.8, 99.8, 99.8], [97.0, 99.8, 99.8], [77.4, 94.2, 96.3]];

/// How many cases the tone measure covered when it was set. The ratchet is ten under, so
/// that the measure cannot hold its percentages by leaving cases out.
const TONES_MEASURED_CASES: usize = 1220;

/// The one-piece cases whose letters share a final consonant between two syllables, and how
/// many of them are the first row with every tone typed, the digit before the shared
/// consonant (`wa0nee3`), when the measure was set: all of them.
const SHARED_CASES: usize = 8;
const SHARED_FIRST: usize = 8;

#[test]
fn typed_tones_hold_their_measure_and_move_no_wanted_text_down() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let cases = eval::load(&repo("eval/gold.tsv")).unwrap_or_else(|why| panic!("CAUSE: {why}"));
    let measure = eval::measure_tones(&engine, &cases);
    assert!(
        measure.plain.cases + 10 >= TONES_MEASURED_CASES,
        "CAUSE: the tone measure covers {} cases, under the {TONES_MEASURED_CASES} it was set on ({} share a consonant, {} are not spelled, {} are too long)",
        measure.plain.cases,
        measure.shared.len(),
        measure.unread,
        measure.too_long
    );
    // The cases whose letters share a final consonant are kept apart and still counted: the
    // digit after the first syllable's own letters, and the consonant after it closing that
    // syllable too, as it does with no digit (docs/spec.md, "Typed Latin to sound").
    assert_eq!(
        (measure.shared_plain.cases, measure.shared.len()),
        (SHARED_CASES, SHARED_CASES),
        "CAUSE: the tone measure keeps {} cases apart for a shared final, not the {SHARED_CASES} it was set on",
        measure.shared.len()
    );
    assert!(
        measure.shared_every.first >= SHARED_FIRST,
        "CAUSE: {} cases with a shared final are the first row with every tone typed, under the {SHARED_FIRST} it was set on: {}",
        measure.shared_every.first,
        (measure.shared.iter())
            .filter(|case| case.toned != Some(0))
            .map(|case| format!("{} {}", case.typed, case.case.thai))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let tallies = [measure.every, measure.last, measure.one_wrong];
    for ((name, tally), measured) in ["every tone typed", "the last tone only", "one tone wrong"]
        .iter()
        .zip(tallies)
        .zip(TONES_MEASURED)
    {
        let percent = |part: usize| part as f64 * 100.0 / tally.cases as f64;
        let got = [
            percent(tally.first),
            percent(tally.top3),
            percent(tally.page),
        ];
        for (what, (got, measured)) in ["first row", "first 3 rows", "first page"]
            .iter()
            .zip(got.into_iter().zip(measured))
        {
            assert!(
                got >= measured - 1.0,
                "CAUSE: with {name}, the text is on the {what} {got:.1}% of the time, under the ratchet of {:.1}%",
                measured - 1.0
            );
        }
    }
    // Typing the right tones never costs a place, case by case and so in every count.
    let worse: Vec<String> = (measure.worse.iter())
        .map(|worse| format!("{} ({}) {}", worse.case.latin, worse.typed, worse.case.thai))
        .collect();
    assert!(
        worse.is_empty(),
        "CAUSE: {} cases stand lower in the rows with every tone typed than without: {}",
        worse.len(),
        worse.join(", ")
    );
    for (with, without) in [
        (measure.every.first, measure.plain.first),
        (measure.every.top3, measure.plain.top3),
        (measure.every.page, measure.plain.page),
    ] {
        assert!(
            with >= without,
            "{with} with every tone typed, {without} without"
        );
    }
}

/// Tries of the tone measure, a tone typed wrong, where a word that shares its final across
/// a digit once came in above the text and pushed it down: the buffer, the text, and its row
/// before finals were shared across digits. `ma0nee4` is the measure's own try; มัน of
/// มันหนี stood above มานี as a row of the start and put it off the first page.
const SHARED_ACROSS_PUSHED: &[(&str, &str, usize)] = &[
    ("ma0nee4", "มานี", 5),
    ("ma0nee2", "มานี", 8),
    ("ma0nee3", "มานี", 9),
    ("mua2kuen2", "เมื่อคืน", 16),
    ("yoo1nai0", "อยู่ไหน", 16),
    ("doo0nang0kan0", "ดูหนังกัน", 11),
    ("doo0nang4kan2", "ดูหนังกัน", 11),
];

#[test]
fn a_final_shared_across_a_digit_pushes_no_text_of_the_tone_measure_down() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let left = LeftContext::default();
    let lower: Vec<String> = (SHARED_ACROSS_PUSHED.iter())
        .filter_map(|&(latin, text, row)| {
            let (rows, _) = session::rows(latin, engine.convert(latin, &left));
            let at = rows.iter().position(|candidate| candidate.text == text);
            (at.is_none_or(|at| at + 1 > row))
                .then(|| format!("{latin} {text}: row {:?}, was {row}", at.map(|at| at + 1)))
        })
        .collect();
    assert!(
        lower.is_empty(),
        "CAUSE: a final shared across a digit pushes these texts down: {}",
        lower.join(", ")
    );
}

/// Minimal sets: words typed with the same letters and told apart by tone alone. For each
/// buffer, the words that must be on the first page with only words of the typed tone above
/// them: the first row is then always a word said with that tone.
const MINIMAL_SETS: &[(&str, &[&str])] = &[
    ("ma0", &["มา"]),
    ("ma3", &["ม้า"]),
    ("ma4", &["หมา"]),
    ("mai1", &["ใหม่"]),
    ("mai2", &["ไม่", "ไหม้"]),
    ("mai3", &["มั้ย", "ไม้"]),
    ("mai4", &["ไหม"]),
    ("kao1", &["เก่า", "ข่าว"]),
    ("khao1", &["ข่าว"]),
    ("kao2", &["เข้า", "ข้าว", "เก้า"]),
    ("khao2", &["เข้า", "ข้าว"]),
    ("kao4", &["เขา", "ขาว"]),
    ("khao4", &["เขา", "ขาว"]),
    ("suea1", &["เสื่อ"]),
    ("suea2", &["เสื้อ"]),
    ("suea4", &["เสือ"]),
    ("klai0", &["ไกล"]),
    ("klai2", &["ใกล้"]),
    ("ka0", &["กา"]),
    ("ka2", &["ค่ะ", "ค่า", "ฆ่า", "ข้า"]),
    ("ka3", &["คะ"]),
    ("ka4", &["ขา"]),
    ("na0", &["นา"]),
    ("na2", &["น่า"]),
    ("na3", &["น้า"]),
    ("na4", &["หนา"]),
    ("pa1", &["ป่า"]),
    ("pa2", &["ป้า", "ผ้า"]),
    ("paa1", &["ป่า"]),
    ("paa2", &["ป้า", "ผ้า"]),
    ("hok1", &["หก"]),
    ("rak3", &["รัก"]),
    ("mak2", &["มาก"]),
    ("mai2dai2", &["ไม่ได้"]),
    // A commoner word of another tone came first here while `tone_cost` was 6.
    ("pai1", &["ไผ่"]),
    ("mak1", &["หมาก"]),
    ("tee1", &["ถี่"]),
    ("khrap1", &["คลับ"]),
    ("ma4kon", &["หมาขน", "หมาคน"]),
    // Loans the spelling rules gave another tone; extra.tsv says how they are said.
    ("chaet3", &["แชท"]),
    ("aep3", &["แอพ", "แอป"]),
    ("lai3", &["ไลฟ์"]),
    // A final typed in full before its digit, where `sawadee` and `wanee` share it.
    ("sa1wat1dee0", &["สวัสดี"]),
    ("wan0nee3", &["วันนี้"]),
    // The same final shared, its digit before it: it closes the syllable the digit ends.
    ("sa1wa1dee0", &["สวัสดี"]),
    ("wa0nee3", &["วันนี้"]),
    ("ya0ngai0", &["ยังไง"]),
    ("ko0nee3", &["คนนี้"]),
    ("a0nee3", &["อันนี้"]),
];

/// Minimal sets the tone cost does not settle yet: a word far commoner than the one typed,
/// said with another tone, still comes first (docs/spec.md, "Known limits"). The test fails
/// when one of them is met, so that it moves up to `MINIMAL_SETS` and a change of the weight
/// shows what it bought.
const MINIMAL_SETS_NOT_MET: &[(&str, &str, &str)] =
    &[("mee1", "หมี่", "มี"), ("laew4", "เหลว", "แล้ว")];

/// The user's own examples of typed tones (docs/spec.md, "Typed Latin to sound"): the rows
/// each must start with. `ma3` is said high by both มะ, the chat question particle, and ม้า;
/// in chat มะ is the commoner, so ม้า is the second row there and first at `maa3`.
const USER_TONE_EXAMPLES: &[(&str, &[&str])] = &[
    ("ma0", &["มา"]),
    ("ma3", &["มะ", "ม้า"]),
    ("maa3", &["ม้า"]),
    ("ma4", &["หมา"]),
    ("mai2dai2", &["ไม่ได้"]),
    ("ka2", &["ค่ะ"]),
    ("ka3", &["คะ"]),
];

#[test]
fn the_users_tone_examples_lead_their_rows() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let left = LeftContext::default();
    let mut failures = Vec::new();
    for &(latin, wanted) in USER_TONE_EXAMPLES {
        let (rows, _) = session::rows(latin, engine.convert(latin, &left));
        let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        if !texts.starts_with(wanted) {
            failures.push(format!("{latin}: {}", texts.join(" ")));
        }
    }
    for &(latin, typed, first) in MINIMAL_SETS_NOT_MET {
        let (rows, _) = session::rows(latin, engine.convert(latin, &left));
        let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        if texts.first() != Some(&first) || !texts[..3.min(texts.len())].contains(&typed) {
            failures.push(format!(
                "{latin}: listed as {first} first and {typed} in the first three, now {}",
                texts.join(" ")
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "CAUSE: the rows of {} typed-tone examples are not as listed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn a_typed_tone_puts_the_words_said_with_it_first() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let left = LeftContext::default();
    let mut failures = Vec::new();
    for &(latin, wanted) in MINIMAL_SETS {
        let (rows, raw_at) = session::rows(latin, engine.convert(latin, &left));
        let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        // A row agrees when the buffer spells it with no syllable against a typed tone.
        let agrees = |text: &str| {
            (engine.explain_text(latin, &left, text))
                .is_some_and(|read| read.words.iter().all(|word| word.tone == 0.0))
        };
        if raw_at == 0 || !agrees(texts[0]) {
            failures.push(format!(
                "{latin}: the first row {} is not said so",
                texts[0]
            ));
        }
        for want in wanted {
            let Some(at) = texts.iter().position(|text| text == want) else {
                failures.push(format!("{latin}: {want} is not offered"));
                continue;
            };
            if at >= PAGE_SIZE || at >= raw_at {
                failures.push(format!(
                    "{latin}: {want} is row {}, off the first page",
                    at + 1
                ));
            }
            if !agrees(want) {
                failures.push(format!(
                    "{latin}: the lexicon does not say {want} with that tone"
                ));
            }
            if let Some(above) = texts[..at].iter().find(|text| !agrees(text)) {
                failures.push(format!(
                    "{latin}: {above}, said with another tone, is above {want}"
                ));
            }
        }
        // The same letters without the digit spell the same words: the digit only orders.
        let plain: String = latin.chars().filter(|c| !c.is_ascii_digit()).collect();
        assert!(
            engine.explain_text(&plain, &left, wanted[0]).is_some(),
            "{plain} does not spell {}",
            wanted[0]
        );
    }
    assert!(
        failures.is_empty(),
        "CAUSE: {} minimal sets fail:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Commits the row with this text as a session does: the first row teaches nothing, any
/// other is learned over the first.
fn pick(engine: &mut Engine, latin: &str, text: &str) {
    let conversion = engine.convert(latin, &LeftContext::default());
    let rows: Vec<&Candidate> = conversion.full.iter().chain(&conversion.prefix).collect();
    let row = rows
        .iter()
        .find(|row| row.text == text)
        .unwrap_or_else(|| panic!("`{latin}` does not offer `{text}`"));
    if row.text != rows[0].text {
        engine.learn(latin, &LeftContext::default(), row, Some(rows[0]));
    }
}

/// Every distinct space-separated piece of the gold set.
fn gold_pieces() -> Vec<String> {
    let cases = eval::load(&repo("eval/gold.tsv")).unwrap_or_else(|why| panic!("CAUSE: {why}"));
    let mut pieces: Vec<String> = cases
        .iter()
        .flat_map(|case| {
            case.latin
                .split(' ')
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|piece| !piece.is_empty())
        .collect();
    pieces.sort();
    pieces.dedup();
    pieces
}

#[test]
fn deliberate_picks_move_only_the_buffers_that_hold_what_they_taught() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let mut engine = Engine::new(&bytes).expect("the lexicon loads");
    let left = LeftContext::default();
    let pieces = gold_pieces();
    let before: Vec<Conversion> = pieces.iter().map(|p| engine.convert(p, &left)).collect();
    let taught = [
        ("kraikinkaikai", "ใครกินไข่ไก่"),
        ("kao", "ข้าว"),
        ("mai", "ไหม"),
        ("yang", "ยัง"),
        ("maha", "มาหา"),
    ];
    // Many picks of the same: each moves only as far as it must.
    for _ in 0..5 {
        for (latin, text) in taught {
            pick(&mut engine, latin, text);
        }
    }
    for (latin, text) in taught {
        let now = engine.convert(latin, &left);
        assert_eq!(now.full[0].text, text, "CAUSE: `{latin}` was taught {text}");
    }
    let memory = engine.memory();
    let spellings: Vec<String> = memory
        .export()
        .lines()
        .filter_map(|line| line.split('\t').next().map(str::to_string))
        .collect();
    let (mut unrelated, mut moved) = (0, Vec::new());
    for (piece, was) in pieces.iter().zip(&before) {
        let now = engine.convert(piece, &left);
        let lower = piece.to_ascii_lowercase().replace('\'', "");
        if !spellings
            .iter()
            .any(|spelling| lower.contains(spelling.as_str()))
        {
            unrelated += 1;
            assert_eq!(
                &now, was,
                "CAUSE: `{piece}` holds nothing taught, yet changed"
            );
            continue;
        }
        let (Some(new), Some(old)) = (now.full.first(), was.full.first()) else {
            continue;
        };
        if new.text != old.text {
            let reads_taught = new.words.iter().any(|word| {
                let letters = UserMemory::spelling(&piece[word.latin.clone()]).unwrap_or_default();
                memory.picks(&letters).iter().any(|p| p.text == word.text)
            });
            assert!(
                reads_taught,
                "CAUSE: `{piece}` moved from {} to {} with no taught word",
                old.text, new.text
            );
            moved.push(format!("{piece}: {} -> {}", old.text, new.text));
        }
    }
    assert!(
        unrelated > pieces.len() / 2,
        "{unrelated} of {}",
        pieces.len()
    );
    // A few buffers that hold a taught word may move to it; most must not.
    assert!(
        moved.len() <= 40,
        "{} moved:\n{}",
        moved.len(),
        moved.join("\n")
    );
    eprintln!(
        "{} of {} pieces moved:\n{}",
        moved.len(),
        pieces.len(),
        moved.join("\n")
    );
}

#[test]
fn typing_the_gold_pieces_and_accepting_the_first_rows_teaches_nothing() {
    // Through a session, as a user who never picks another row: Space until each piece is
    // committed, one piece after another so each has the one before as its context.
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let mut engine = Engine::new(&bytes).expect("the lexicon loads");
    let mut session = Session::new();
    for _ in 0..2 {
        for piece in gold_pieces() {
            for letter in piece.chars() {
                session.handle_key(Key::Char(letter), &mut engine);
            }
            for _ in 0..piece.len() + 1 {
                if session.view().rows.is_empty() {
                    break;
                }
                session.handle_key(Key::Space, &mut engine);
            }
        }
    }
    assert_eq!(
        engine.export_memory(),
        "",
        "CAUSE: accepting first rows taught the engine"
    );
}

#[test]
fn every_reading_on_the_first_page_picked_twice_is_first() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let mut engine = Engine::new(&bytes).expect("the lexicon loads");
    let mut checked = 0;
    let mut late = Vec::new();
    for piece in gold_pieces() {
        engine.import_memory("");
        let fresh = engine.convert(&piece, &LeftContext::default());
        for row in fresh.full.iter().skip(1) {
            engine.import_memory("");
            pick(&mut engine, &piece, &row.text);
            pick(&mut engine, &piece, &row.text);
            checked += 1;
            if engine.convert(&piece, &LeftContext::default()).full[0].text != row.text {
                late.push(format!("{piece} {}", row.text));
            }
        }
    }
    assert!(checked > 4000, "{checked}");
    assert!(
        late.is_empty(),
        "CAUSE: {} of {checked} readings are not first after two picks, such as {:?}",
        late.len(),
        &late[..late.len().min(10)]
    );
}

#[test]
fn accepting_the_first_row_never_pushes_the_right_answer_off_the_page() {
    // The live test's case: kraikinkaikai accepted with Space five times, through a session.
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let mut engine = Engine::new(&bytes).expect("the lexicon loads");
    for round in 0..5 {
        let mut session = Session::new();
        for letter in "kraikinkaikai".chars() {
            session.handle_key(Key::Char(letter), &mut engine);
        }
        let page: Vec<String> = session
            .view()
            .rows
            .into_iter()
            .map(|row| row.text)
            .collect();
        assert!(
            page.iter().any(|text| text == "ใครกินไข่ไก่"),
            "CAUSE: after {round} accepts the first page is {page:?}"
        );
        session.handle_key(Key::Space, &mut engine);
    }
}

/// The rest of `latin` after the prefix row for `word`, which must be offered.
fn rest_after_prefix<'l>(conversion: &Conversion, latin: &'l str, word: &str) -> &'l str {
    let row = conversion
        .prefix
        .iter()
        .find(|row| row.text == word)
        .unwrap_or_else(|| panic!("CAUSE: `{latin}` does not offer {word} alone"));
    &latin[row.latin_len..]
}

#[test]
fn a_first_word_picked_alone_leaves_the_next_word_its_first_letter() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    // Buffer, first word, the rest after picking it, and what the rest should offer. The
    // first reading of the whole buffer does not begin with the word at the longer length.
    let cases = [
        ("maharaomai", "มา", "haraomai", "หาเราไม่"),
        ("korong", "ขอ", "rong", "ร้อง"),
        ("teehong", "ที่", "hong", "ห้อง"),
        ("haroi", "ห้า", "roi", "ร้อย"),
        // Before the h/r rule, this took the h.
        ("doohok", "ดู", "hok", "หก"),
    ];
    for (latin, word, rest, meant) in cases {
        let conversion = engine.convert(latin, &LeftContext::default());
        assert_eq!(
            rest_after_prefix(&conversion, latin, word),
            rest,
            "CAUSE: {word} took the wrong letters of `{latin}`"
        );
        let after = LeftContext {
            last_word: Some(word.to_string()),
            at_start: false,
        };
        let next = engine.convert(rest, &after);
        assert!(
            next.full.iter().take(3).any(|c| c.text == meant),
            "CAUSE: after {word}, `{rest}` does not offer {meant} in its first three"
        );
    }
}

#[test]
fn the_first_word_of_the_first_reading_leads_the_prefix_rows_at_its_own_letters() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    // A word typed with its own final r or h before a word that starts with a vowel: the
    // h/r rule must not cut it.
    for (latin, word, rest) in [
        ("gorarai", "ก็", "arai"),
        ("korik", "ก็", "ik"),
        ("laewkorao", "แล้วก็", "ao"),
        ("prayuthok", "ประยุทธ์", "ok"),
    ] {
        let conversion = engine.convert(latin, &LeftContext::default());
        assert_eq!(conversion.full[0].words[0].text, word, "CAUSE: `{latin}`");
        assert_eq!(
            rest_after_prefix(&conversion, latin, word),
            rest,
            "CAUSE: {word} took the wrong letters of `{latin}`"
        );
    }
    // Every gold piece, and every two gold words typed together across an h or r: when the
    // first reading has more than one word, its first word is the first prefix row, at the
    // same letters.
    let pieces = gold_pieces();
    let words: Vec<&String> = pieces.iter().filter(|piece| piece.len() <= 12).collect();
    let edge = |a: &str, b: &str| {
        let (last, first) = (a.as_bytes()[a.len() - 1], b.as_bytes()[0]);
        let vowel = |letter: u8| b"aeiou".contains(&letter);
        (b"hr".contains(&last) && vowel(first)) || (vowel(last) && b"hr".contains(&first))
    };
    let mut buffers: Vec<String> = pieces.clone();
    for a in &words {
        for b in &words {
            if edge(a, b) {
                buffers.push(format!("{a}{b}"));
            }
        }
    }
    let mut wrong = Vec::new();
    for latin in &buffers {
        let conversion = engine.convert(latin, &LeftContext::default());
        let Some(best) = conversion.full.first().filter(|best| best.words.len() > 1) else {
            continue;
        };
        let lead = &best.words[0];
        if conversion.full.iter().any(|row| row.text == lead.text) {
            continue;
        }
        let ok = conversion
            .prefix
            .first()
            .is_some_and(|row| row.text == lead.text && row.words[0] == *lead);
        if !ok {
            wrong.push(latin.clone());
        }
    }
    assert!(
        wrong.is_empty(),
        "CAUSE: {} buffers do not lead with the first reading's first word, such as {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
}
