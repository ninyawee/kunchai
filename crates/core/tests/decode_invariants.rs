//! What holds for every buffer, checked over many of them on a made-up lexicon of 3,000
//! words: the shape `Conversion` promises, the same answer twice, and no panic.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::made::{Made, Random, make_lexicon, make_lexicon_without_tones};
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
            typed.as_bytes()[0].is_ascii_alphabetic(),
            "{latin}: {typed:?} does not start with a letter"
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

/// A buffer with tone digits for round `round`: words typed with their tones, then changed
/// in a way the round picks.
fn toned_buffer(made: &Made, random: &mut Random, round: usize) -> String {
    let mut buffer = String::new();
    let letters = 1 + random.next() as usize % 40;
    while buffer.len() < letters {
        let word = random.skewed(made.toned.len(), 2.0);
        // Some words without their digits, so that only some syllables have a typed tone.
        match random.next() % 4 {
            0 => buffer.push_str(&made.spellings[word]),
            _ => buffer.push_str(&made.toned[word]),
        }
    }
    let mut bytes = buffer.into_bytes();
    match round % 5 {
        // As typed, every tone right.
        0 => {}
        // Some tones wrong.
        1 => {
            for byte in &mut bytes {
                if byte.is_ascii_digit() && random.next().is_multiple_of(3) {
                    *byte = b'0' + (random.next() % 5) as u8;
                }
            }
        }
        // Cut anywhere: the last syllable may be half written, or the last digit missing.
        2 => bytes.truncate(letters),
        // Apostrophes after digits and letters, and capitals.
        3 => {
            for _ in 0..1 + random.next() % 3 {
                let at = 1 + random.next() as usize % bytes.len();
                if at == bytes.len() || !bytes[at].is_ascii_digit() {
                    bytes.insert(at, b'\'');
                }
            }
            for byte in &mut bytes {
                if random.next().is_multiple_of(4) {
                    byte.make_ascii_uppercase();
                }
            }
        }
        // Any letters at all, a digit after some of them.
        _ => {
            let mut any = Vec::new();
            for _ in 0..bytes.len() {
                any.push(b'a' + (random.next() % 26) as u8);
                if random.next().is_multiple_of(3) {
                    any.push(b'0' + (random.next() % 5) as u8);
                }
            }
            bytes = any;
        }
    }
    bytes.truncate(kunchai_core::convert::MAX_BUFFER);
    String::from_utf8(bytes).expect("ASCII")
}

#[test]
fn a_buffer_with_tone_digits_gives_a_well_formed_conversion_and_the_same_one_twice() {
    let made = make_lexicon(3_000, 30_000);
    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let mut random = Random(0x1f83_d9ab_fb41_bd6b);
    let (mut covered, mut toned) = (0, 0);
    for round in 0..1_200 {
        let latin = toned_buffer(&made, &mut random, round);
        toned += usize::from(latin.bytes().any(|byte| byte.is_ascii_digit()));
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
    assert!(toned >= 1_000, "only {toned} of 1200 buffers held a digit");
    assert!(covered >= 400, "only {covered} of 1200 buffers were read");
}

/// A tone digit does three things and no more: it ends a syllable as an apostrophe does; it
/// lets a final consonant typed right after it also close that syllable, as the same letters
/// with no digit would; and it adds the tone cost to the words that say that syllable with
/// another tone. With an apostrophe after it, the second is gone.
#[test]
fn a_tone_digit_is_an_apostrophe_a_shared_final_and_a_cost() {
    let made = make_lexicon(3_000, 30_000);
    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let free = Weights {
        tone_cost: 0.0,
        ..Weights::default()
    };
    let costless = Engine::with_weights(&made.bytes, free).expect("the made lexicon");
    let mut random = Random(0x5be0_cd19_137e_2179);
    let left = LeftContext::default();
    let (mut moved, mut dearer, mut shared) = (0, 0, 0);
    for round in 0..600 {
        let latin = toned_buffer(&made, &mut random, round);
        // The same with an apostrophe after every digit, which keeps the final from sharing,
        // and with the digits then apostrophes too: the same length, letter for letter.
        let mut fenced = String::new();
        let mut chars = latin.chars().peekable();
        while let Some(c) = chars.next() {
            fenced.push(c);
            if c.is_ascii_digit() && chars.peek().is_some_and(char::is_ascii_alphabetic) {
                fenced.push('\'');
            }
        }
        if fenced.len() > kunchai_core::convert::MAX_BUFFER {
            continue;
        }
        let apostrophes: String = (fenced.chars())
            .map(|c| if c.is_ascii_digit() { '\'' } else { c })
            .collect();
        // Costing nothing, the fenced digits are apostrophes. (A completion is not compared
        // when a digit follows the last letter: the syllable before it is then typed in full,
        // which an apostrophe does not say.)
        let (with, plain) = (
            costless.convert(&fenced, &left),
            costless.convert(&apostrophes, &left),
        );
        assert_eq!(with.full, plain.full, "{fenced}");
        assert_eq!(with.prefix, plain.prefix, "{fenced}");
        let last_typed = fenced.trim_end_matches('\'');
        if !last_typed.ends_with(|c: char| c.is_ascii_digit()) {
            assert_eq!(with.completions, plain.completions, "{fenced}");
        }
        // Not fenced, the digits give every reading the fenced ones give, at no more cost,
        // and a reading they give besides shares a final consonant across a digit.
        let open = costless.convert(&latin, &left);
        for row in &with.full {
            let read = costless.explain_text(&latin, &left, &row.text);
            let read = read.unwrap_or_else(|| panic!("{latin}: {} is not spelled", row.text));
            assert!(read.total <= row.cost + 1e-3, "{latin}: {}", row.text);
        }
        for row in &open.full {
            let fenced_cost = costless.explain_text(&fenced, &left, &row.text);
            if fenced_cost.is_some_and(|read| (read.total - row.cost).abs() < 1e-3) {
                continue;
            }
            let read = costless
                .explain_text(&latin, &left, &row.text)
                .expect("a reading");
            let at_a_digit =
                |end: &usize| latin.as_bytes().get(*end).is_some_and(u8::is_ascii_digit);
            assert!(
                (read.words.iter())
                    .any(|word| word.shares_consonant && word.syllable_ends.iter().any(at_a_digit)),
                "{latin}: {} is read only across a digit, and shares no final there",
                row.text
            );
            shared += 1;
        }
        // At its cost, no reading is cheaper than it is with apostrophes, and the first
        // reading moves only to one that the apostrophes also give.
        let toned = engine.convert(&fenced, &left);
        for row in &toned.full {
            let bare = engine.explain_text(&apostrophes, &left, &row.text);
            let bare = bare.unwrap_or_else(|| panic!("{fenced}: {} is not spelled", row.text));
            assert!(row.cost >= bare.total - 1e-3, "{fenced}: {}", row.text);
            dearer += usize::from(row.cost > bare.total + 1.0);
        }
        moved += usize::from(
            toned.full.first().map(|row| &row.text) != plain.full.first().map(|row| &row.text),
        );
    }
    assert!(
        dearer > 100,
        "the tone cost was added to only {dearer} readings"
    );
    assert!(moved >= 5, "the digits changed only {moved} first readings");
    assert!(
        shared >= 20,
        "only {shared} readings shared a final across a digit"
    );
}

/// The tones in the lexicon do nothing until a digit is typed: over buffers without digits,
/// an engine answers exactly as one whose lexicon says every syllable mid and holds no
/// second way to say a word with other tones, as lexicons were before they held tones.
/// Whatever is picked, both learn the same.
#[test]
fn without_digits_the_tones_of_the_lexicon_change_nothing() {
    let made = make_lexicon(3_000, 30_000);
    let flat = make_lexicon_without_tones(3_000, 30_000);
    assert_eq!(made.spellings, flat.spellings);
    assert_ne!(made.bytes, flat.bytes);
    let mut toned = Engine::new(&made.bytes).expect("the made lexicon");
    let mut toneless = Engine::new(&flat.bytes).expect("the made lexicon");
    assert!(toned.lexicon().reading_count() > toneless.lexicon().reading_count() + 300);
    let mut random = Random(0x9b05_688c_2b3e_6c1f);
    let mut read = 0;
    for round in 0..1_500 {
        let latin = buffer(&made, &mut random, round);
        let left = match round % 3 {
            0 => LeftContext::default(),
            1 => kit::at_start(),
            _ => kit::after(toned.lexicon().text(kunchai_core::lexicon::WordId(
                (random.next() % 3_000) as u32,
            ))),
        };
        let conversion = toned.convert(&latin, &left);
        assert_eq!(conversion, toneless.convert(&latin, &left), "{latin}");
        read += usize::from(!conversion.full.is_empty());
        let total = |engine: &Engine| {
            let explained = engine.explain(&latin, &left)?;
            let parts: Vec<(String, f32, f32, f32, f32)> = (explained.words.iter())
                .map(|word| {
                    assert_eq!(word.tone, 0.0, "{latin}");
                    (
                        word.text.clone(),
                        word.count,
                        word.spelling,
                        word.penalty,
                        word.memory,
                    )
                })
                .collect();
            Some((explained.total, parts))
        };
        assert_eq!(total(&toned), total(&toneless), "{latin}");
        // From the half-way round on, some row is picked in both, as a user might.
        if round >= 500 && round % 2 == 0 {
            let rows: Vec<&Candidate> = (conversion.full.iter())
                .chain(&conversion.prefix)
                .chain(&conversion.completions)
                .collect();
            if !rows.is_empty() {
                let row = rows[random.next() as usize % rows.len()];
                for _ in 0..1 + random.next() % 2 {
                    toned.learn(&latin, &left, row, conversion.first());
                    toneless.learn(&latin, &left, row, conversion.first());
                }
                assert_eq!(
                    toned.convert(&latin, &left),
                    toneless.convert(&latin, &left),
                    "{latin}"
                );
            }
        }
        assert_eq!(toned.export_memory(), toneless.export_memory(), "{latin}");
    }
    assert!(read >= 500, "only {read} of 1500 buffers were read");
    assert!(toned.memory().len() > 100, "{}", toned.memory().len());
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
