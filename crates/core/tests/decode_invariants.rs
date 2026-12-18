//! What holds for every buffer, checked over many of them on a made-up lexicon of 3,000
//! words: the shape `Conversion` promises, the same answer twice, and no panic.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::made::{Made, Random, make_lexicon};
use kunchai_core::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use kunchai_core::decode::{COMPLETION_LIMIT, COMPLETION_TYPED, FULL_LIMIT, PREFIX_LIMIT, Weights};
use kunchai_core::engine::Engine;

/// A buffer for round `round`: words as typed, then made stranger in a way the round picks.
fn buffer(made: &Made, random: &mut Random, round: usize) -> String {
    let mut buffer = String::new();
    let letters = 1 + random.next() as usize % 40;
    while buffer.len() < letters {
        buffer.push_str(&made.spellings[random.skewed(made.spellings.len(), 2.0)]);
    }
    let mut bytes = buffer.into_bytes();
    match round % 6 {
        // As typed.
        0 => {}
        // Cut anywhere, so the last syllable may be half written.
        1 => bytes.truncate(letters),
        // Apostrophes anywhere, also doubled and at the ends.
        2 => {
            for _ in 0..1 + random.next() % 4 {
                let at = random.next() as usize % (bytes.len() + 1);
                bytes.insert(at, b'\'');
            }
        }
        // Capitals anywhere.
        3 => {
            for byte in &mut bytes {
                if random.next().is_multiple_of(3) {
                    byte.make_ascii_uppercase();
                }
            }
        }
        // A few letters replaced.
        4 => {
            for _ in 0..1 + random.next() % 3 {
                let at = random.next() as usize % bytes.len();
                bytes[at] = b'a' + (random.next() % 26) as u8;
            }
        }
        // Any letters at all.
        _ => {
            for byte in &mut bytes {
                *byte = b'a' + (random.next() % 26) as u8;
            }
        }
    }
    String::from_utf8(bytes).expect("ASCII")
}

fn check_words(engine: &Engine, latin: &str, candidate: &Candidate) {
    assert!(
        !candidate.words.is_empty(),
        "{latin}: a reading with no words"
    );
    let joined: String = candidate.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(joined, candidate.text, "{latin}");
    assert!(candidate.cost.is_finite(), "{latin}");
    let mut before: Option<&CandidateWord> = None;
    for word in &candidate.words {
        assert!(
            engine.lexicon().find(&word.text).is_some(),
            "{latin}: {}",
            word.text
        );
        let typed = latin
            .get(word.latin.clone())
            .expect("a range inside the buffer");
        assert!(
            typed.bytes().any(|b| b.is_ascii_alphabetic()),
            "{latin}: {typed:?}"
        );
        assert!(
            typed.as_bytes()[0] != b'\'',
            "{latin}: {typed:?} starts with an apostrophe"
        );
        if let Some(before) = before {
            // Two words overlap by at most a shared final consonant, and never leave a gap.
            assert!(word.latin.start > before.latin.start, "{latin}");
            assert!(word.latin.start <= before.latin.end, "{latin}");
            assert!(word.latin.end > before.latin.end, "{latin}");
        }
        before = Some(word);
    }
}

fn check(engine: &Engine, latin: &str, left: &LeftContext, conversion: &Conversion) {
    assert!(conversion.full.len() <= FULL_LIMIT, "{latin}");
    assert!(conversion.prefix.len() <= PREFIX_LIMIT, "{latin}");
    let first_letter = latin.len() - latin.trim_start_matches('\'').len();

    for (rank, candidate) in conversion.full.iter().enumerate() {
        check_words(engine, latin, candidate);
        assert_eq!(candidate.latin_len, latin.len(), "{latin}");
        assert_eq!(candidate.words[0].latin.start, first_letter, "{latin}");
        assert_eq!(
            candidate.words.last().expect("a word").latin.end,
            latin.len(),
            "{latin}"
        );
        for earlier in &conversion.full[..rank] {
            assert_ne!(
                earlier.text, candidate.text,
                "{latin}: a reading comes twice"
            );
            assert!(
                earlier.cost <= candidate.cost,
                "{latin}: readings out of order"
            );
        }
        let spelled = engine.explain_text(latin, left, &candidate.text);
        assert!(
            spelled.is_some(),
            "{latin}: offers {} but cannot spell it",
            candidate.text
        );
    }

    for (rank, candidate) in conversion.prefix.iter().enumerate() {
        check_words(engine, latin, candidate);
        assert_eq!(candidate.words.len(), 1, "{latin}");
        assert_eq!(candidate.words[0].latin.start, first_letter, "{latin}");
        assert!(candidate.latin_len > first_letter && candidate.latin_len <= latin.len());
        assert!(
            candidate.latin_len <= candidate.words[0].latin.end,
            "{latin}"
        );
        assert!(
            conversion
                .full
                .iter()
                .all(|full| full.text != candidate.text),
            "{latin}"
        );
        for earlier in &conversion.prefix[..rank] {
            assert_ne!(
                earlier.text, candidate.text,
                "{latin}: a prefix comes twice"
            );
        }
    }
    // Words that begin a whole reading come first by that reading's cost, then the rest by
    // their own cost: the costs rise, falling at most once, where the second group starts.
    let falls = conversion
        .prefix
        .windows(2)
        .filter(|pair| pair[1].cost < pair[0].cost)
        .count();
    assert!(falls <= 1, "{latin}: prefixes out of order");

    assert!(conversion.completions.len() <= COMPLETION_LIMIT, "{latin}");
    assert!(
        !conversion.completion_first || !conversion.completions.is_empty(),
        "{latin}"
    );
    for (rank, candidate) in conversion.completions.iter().enumerate() {
        check_words(engine, latin, candidate);
        assert_eq!(candidate.latin_len, latin.len(), "{latin}");
        assert_eq!(candidate.words[0].latin.start, first_letter, "{latin}");
        let last = candidate.words.last().expect("a word");
        assert_eq!(last.latin.end, latin.len(), "{latin}");
        let typed = latin[last.latin.clone()].bytes();
        assert!(
            typed.filter(u8::is_ascii_alphabetic).count() >= COMPLETION_TYPED,
            "{latin}: {} completed from too few letters",
            candidate.text
        );
        let rows = conversion.full.iter().chain(&conversion.prefix);
        assert!(
            rows.chain(&conversion.completions[..rank])
                .all(|other| other.text != candidate.text),
            "{latin}: {} comes twice",
            candidate.text
        );
        // In order of cost, but for the one picked twice, which is put first.
        let settled = usize::from(conversion.completion_first);
        if rank > settled {
            let earlier = &conversion.completions[rank - 1];
            assert!(
                earlier.cost <= candidate.cost,
                "{latin}: completions out of order"
            );
        }
    }
}

/// The same engine with completions turned off.
fn without_completions(bytes: &[u8]) -> Engine {
    let weights = Weights {
        complete_cost: f32::INFINITY,
        ..Weights::default()
    };
    Engine::with_weights(bytes, weights).expect("the made lexicon")
}

/// Completions never change the readings that spell every letter or the one-word readings of
/// the start: they are found apart, at a node of their own (docs/spec.md, "Decoder").
#[test]
fn completions_leave_full_and_prefix_as_they_are() {
    let made = make_lexicon(3_000, 30_000);
    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let plain = without_completions(&made.bytes);
    let mut random = Random(0x510e_527f_ade6_82d1);
    let mut completed = 0;
    for round in 0..1_200 {
        let latin = buffer(&made, &mut random, round);
        let left = match round % 2 {
            0 => LeftContext::default(),
            _ => kit::after(engine.lexicon().text(kunchai_core::lexicon::WordId(
                (random.next() % 3_000) as u32,
            ))),
        };
        let with = engine.convert(&latin, &left);
        let without = plain.convert(&latin, &left);
        assert_eq!(with.full, without.full, "{latin}");
        assert_eq!(with.prefix, without.prefix, "{latin}");
        assert_eq!(without.completions, [], "{latin}");
        completed += usize::from(!with.completions.is_empty());
    }
    assert!(
        completed > 300,
        "only {completed} of 1200 buffers completed"
    );
}

#[test]
fn every_buffer_gives_a_well_formed_conversion_and_the_same_one_twice() {
    let made = make_lexicon(3_000, 30_000);
    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let mut random = Random(0x6a09_e667_f3bc_c909);
    let mut covered = 0;
    for round in 0..1_200 {
        let latin = buffer(&made, &mut random, round);
        let left = match round % 3 {
            0 => LeftContext::default(),
            1 => kit::at_start(),
            _ => kit::after(engine.lexicon().text(kunchai_core::lexicon::WordId(
                (random.next() % 3_000) as u32,
            ))),
        };
        let conversion = engine.convert(&latin, &left);
        check(&engine, &latin, &left, &conversion);
        assert_eq!(engine.convert(&latin, &left), conversion, "{latin}");
        if let Some(best) = conversion.full.first() {
            covered += 1;
            let explained = engine.explain(&latin, &left).expect("a path");
            assert_eq!(explained.text, best.text, "{latin}");
            assert!((explained.total - best.cost).abs() < 1e-3, "{latin}");
        } else {
            assert_eq!(engine.explain(&latin, &left), None, "{latin}");
        }
    }
    // A third of the rounds leave the words whole, and those that fit the buffer are read.
    assert!(covered >= 400, "only {covered} of 1200 buffers were read");
}

#[test]
fn a_buffer_of_whole_words_is_read_whatever_its_case() {
    let made = make_lexicon(3_000, 30_000);
    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let mut random = Random(0xbb67_ae85_84ca_a73b);
    for round in 0..300 {
        let latin = buffer(&made, &mut random, if round % 2 == 0 { 0 } else { 3 });
        if latin.len() > kunchai_core::convert::MAX_BUFFER {
            continue;
        }
        let conversion = engine.convert(&latin, &LeftContext::default());
        assert!(!conversion.full.is_empty(), "{latin} was not read");
        let lower = engine.convert(&latin.to_ascii_lowercase(), &LeftContext::default());
        assert_eq!(conversion, lower, "{latin}");
    }
}

#[test]
fn learning_anything_keeps_conversions_well_formed_and_spellable() {
    let made = make_lexicon(3_000, 30_000);
    let mut engine = Engine::new(&made.bytes).expect("the made lexicon");
    let mut random = Random(0x3c6e_f372_fe94_f82b);
    let left = LeftContext::default();
    let mut latins = Vec::new();
    for round in 0..400 {
        let latin = buffer(&made, &mut random, round % 4);
        let conversion = engine.convert(&latin, &left);
        // Commit any row, as a user might; twice, so that it becomes a favourite.
        let rows: Vec<&Candidate> = (conversion.full.iter())
            .chain(&conversion.prefix)
            .chain(&conversion.completions)
            .collect();
        if !rows.is_empty() {
            let row = rows[random.next() as usize % rows.len()];
            engine.learn(&latin, &left, row, None);
            engine.learn(&latin, &left, row, None);
        }
        // And tell it things no session would: a pick for other letters, ranges off the end.
        let stray = Candidate {
            text: engine
                .lexicon()
                .text(kunchai_core::lexicon::WordId(round as u32))
                .to_string(),
            latin_len: latin.len() + 5,
            words: vec![CandidateWord {
                text: engine
                    .lexicon()
                    .text(kunchai_core::lexicon::WordId(round as u32))
                    .to_string(),
                latin: (random.next() as usize % 70)..(random.next() as usize % 70),
            }],
            cost: f32::NAN,
        };
        engine.learn(&latin, &LeftContext::default(), &stray, None);
        latins.push(latin);
    }
    // Rows that already lead, and the words a row shares with the one that leads, teach
    // nothing.
    assert!(engine.memory().len() > 100, "{}", engine.memory().len());
    for latin in &latins {
        let conversion = engine.convert(latin, &left);
        check(&engine, latin, &left, &conversion);
        assert_eq!(engine.convert(latin, &left), conversion, "{latin}");
    }

    // Whatever was learned, completions still leave `full` and `prefix` as they are.
    let mut plain = without_completions(&made.bytes);
    plain.import_memory(&engine.export_memory());
    for latin in &latins {
        let (with, without) = (engine.convert(latin, &left), plain.convert(latin, &left));
        assert_eq!(with.full, without.full, "{latin}");
        assert_eq!(with.prefix, without.prefix, "{latin}");
    }
    // The memory round-trips, and the restored engine answers the same.
    let mut restored = Engine::new(&made.bytes).expect("the made lexicon");
    restored.import_memory(&engine.export_memory());
    assert_eq!(restored.export_memory(), engine.export_memory());
    for latin in latins.iter().take(100) {
        assert_eq!(
            restored.convert(latin, &left),
            engine.convert(latin, &left),
            "{latin}"
        );
    }
}
