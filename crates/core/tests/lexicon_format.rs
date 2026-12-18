//! The lexicon's byte format through its public face: what is built is read back, the same
//! inputs give the same bytes, and bytes that are not a lexicon are refused, never trusted.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::{reading, reading_with, syls, tones};
use kunchai_core::lexicon::{
    Counts, FORMAT_VERSION, Lexicon, LexiconBuilder, LexiconError, MAGIC, Totals, WordId,
};
use kunchai_core::phon::{Tone, TonedReading};

fn small() -> LexiconBuilder {
    let mut builder = LexiconBuilder::new();
    builder.set_totals(50_000, 9_000);
    builder.set_sentences(4_000, 1_200);
    let khon = builder.add_word("คน", 900, 400, &[reading("khon")]);
    let di = builder.add_word("ดี", 850, 300, &[reading("di:")]);
    let phon = builder.add_word(
        "ผล",
        120,
        15,
        &[reading("phon4"), reading_with("phon4.la3", 1.25)],
    );
    let may = builder.add_word("ไหม", 80, 260, &[reading("may4"), reading("may3")]);
    builder.add_bigram(khon, di, 70, 12);
    builder.add_bigram(None, khon, 40, 9);
    builder.add_bigram(di, may, 0, 31);
    builder.add_bigram(may, None, 22, 140);
    builder.add_bigram(phon, di, 3, 0);
    builder
}

#[test]
fn what_is_built_is_read_back() {
    let lexicon = Lexicon::from_bytes(&small().build()).expect("a lexicon");
    assert_eq!(lexicon.len(), 4);
    assert!(!lexicon.is_empty());
    // ไหม is said rising, or high as a question particle: two readings of one syllable.
    assert_eq!(lexicon.reading_count(), 6);
    assert_eq!(lexicon.pair_count(), 5);
    assert_eq!(
        lexicon.totals(),
        Totals {
            formal: 50_000,
            casual: 9_000
        }
    );
    assert_eq!(
        lexicon.sentences(),
        Totals {
            formal: 4_000,
            casual: 1_200
        }
    );

    let id = |thai: &str| {
        lexicon
            .find(thai)
            .unwrap_or_else(|| panic!("{thai} is missing"))
    };
    for thai in ["คน", "ดี", "ผล", "ไหม"] {
        assert_eq!(lexicon.text(id(thai)), thai);
    }
    assert_eq!(lexicon.find("แมว"), None);
    assert_eq!(lexicon.find(""), None);
    assert_eq!(
        lexicon.counts(id("ผล")),
        Counts {
            formal: 120,
            casual: 15
        }
    );
    let readings = |thai: &str| -> Vec<(Vec<_>, Vec<Tone>, f32)> {
        lexicon
            .readings(id(thai))
            .map(|(syls, tones, penalty)| (syls.to_vec(), tones.to_vec(), penalty))
            .collect()
    };
    assert_eq!(
        readings("ผล"),
        [
            (syls("phon"), vec![Tone::Rising], 0.0),
            (syls("phon.la"), vec![Tone::Rising, Tone::High], 1.25)
        ]
    );
    assert_eq!(
        readings("ไหม"),
        [
            (syls("may"), vec![Tone::Rising], 0.0),
            (syls("may"), vec![Tone::High], 0.0)
        ]
    );
    assert_eq!(readings("คน"), [(syls("khon"), tones("khon"), 0.0)]);

    let pair = |prev: Option<&str>, next: Option<&str>| lexicon.pair(prev.map(id), next.map(id));
    let counts = |formal, casual| Counts { formal, casual };
    assert_eq!(pair(Some("คน"), Some("ดี")), counts(70, 12));
    assert_eq!(pair(None, Some("คน")), counts(40, 9));
    assert_eq!(pair(Some("ดี"), Some("ไหม")), counts(0, 31));
    assert_eq!(pair(Some("ไหม"), None), counts(22, 140));
    assert_eq!(pair(Some("ดี"), Some("คน")), counts(0, 0));
    assert_eq!(pair(None, None), counts(0, 0));
}

#[test]
fn ids_the_lexicon_does_not_have_are_answered_without_a_panic() {
    let lexicon = Lexicon::from_bytes(&small().build()).expect("a lexicon");
    let nowhere = WordId(4_000_000);
    assert_eq!(lexicon.text(nowhere), "");
    assert_eq!(lexicon.counts(nowhere), Counts::default());
    assert_eq!(lexicon.readings(nowhere).count(), 0);
    assert_eq!(
        lexicon.pair(Some(nowhere), Some(WordId(0))),
        Counts::default()
    );
    assert_eq!(
        lexicon.pair(Some(WordId(0)), Some(nowhere)),
        Counts::default()
    );
    assert!(lexicon.reading_syls(99).is_empty());
}

#[test]
fn the_sound_index_leads_from_syllables_to_words() {
    let lexicon = Lexicon::from_bytes(&small().build()).expect("a lexicon");
    let sounds = lexicon.sounds();
    let walk = |written: &str| {
        let mut node = sounds.root();
        for syl in syls(written) {
            node = sounds.find(node, syl)?;
        }
        let words: Vec<(&str, f32)> = sounds
            .soundings(node)
            .iter()
            .map(|sounding| (lexicon.text(sounding.word), sounding.penalty))
            .collect();
        Some(words)
    };
    assert_eq!(walk("khon"), Some(vec![("คน", 0.0)]));
    assert_eq!(walk("phon"), Some(vec![("ผล", 0.0)]));
    assert_eq!(walk("phon.la"), Some(vec![("ผล", 1.25)]));
    // Tones are not part of the walk: both ways to say ไหม sit at the one place.
    assert_eq!(walk("may"), Some(vec![("ไหม", 0.0), ("ไหม", 0.0)]));
    assert_eq!(walk("kon"), None);
    assert_eq!(walk("phon.la.may"), None);
    assert!(sounds.soundings(sounds.root()).is_empty());
    let first: Vec<_> = sounds.children(sounds.root()).to_vec();
    assert_eq!(first.len(), 4);
    assert!(first.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn the_same_inputs_give_the_same_bytes_in_any_order() {
    let bytes = small().build();
    assert_eq!(small().build(), bytes);

    let mut builder = LexiconBuilder::new();
    let may = builder.add_word("ไหม", 80, 260, &[reading("may4"), reading("may3")]);
    let di = builder.add_word("ดี", 850, 300, &[reading("di:")]);
    builder.add_bigram(may, None, 22, 140);
    builder.set_sentences(4_000, 1_200);
    let phon = builder.add_word("ผล", 120, 15, &[reading("phon4")]);
    let khon = builder.add_word("คน", 900, 400, &[reading("khon")]);
    builder.add_bigram(phon, di, 3, 0);
    builder.add_bigram(di, may, 0, 31);
    builder.add_bigram(None, khon, 40, 9);
    builder.add_bigram(khon, di, 70, 12);
    let again = builder.add_word("ผล", 0, 0, &[reading_with("phon4.la3", 1.25)]);
    assert_eq!(again, phon);
    builder.set_totals(50_000, 9_000);
    assert_eq!(builder.build(), bytes);
}

#[test]
fn adding_a_word_again_adds_its_counts_and_merges_its_readings() {
    let mut builder = LexiconBuilder::new();
    let penalised = |penalty: f32| reading_with("phon4", penalty);
    let first = builder.add_word("ผล", 100, 10, &[penalised(2.0)]);
    let second = builder.add_word("ผล", 20, 5, &[penalised(0.5), reading("phon4.la3")]);
    // The same syllables said with another tone are another reading, with its own penalty.
    let third = builder.add_word("ผล", 1, 1, &[penalised(3.0), reading_with("phon0", 4.0)]);
    assert!(first.is_some());
    assert_eq!((first, first), (second, third));
    builder.add_bigram(first, None, 4, 0);
    builder.add_bigram(first, None, 5, 2);

    let lexicon = Lexicon::from_bytes(&builder.build()).expect("a lexicon");
    let word = lexicon.find("ผล").expect("ผล");
    assert_eq!(
        lexicon.counts(word),
        Counts {
            formal: 121,
            casual: 16
        }
    );
    let readings: Vec<(Vec<_>, Vec<Tone>, f32)> = lexicon
        .readings(word)
        .map(|(syls, tones, penalty)| (syls.to_vec(), tones.to_vec(), penalty))
        .collect();
    assert_eq!(
        readings,
        [
            (syls("phon"), vec![Tone::Rising], 0.5),
            (syls("phon.la"), vec![Tone::Rising, Tone::High], 0.0),
            (syls("phon"), vec![Tone::Mid], 4.0)
        ]
    );
    assert_eq!(
        lexicon.pair(Some(word), None),
        Counts {
            formal: 9,
            casual: 2
        }
    );
}

#[test]
fn a_word_that_cannot_be_typed_or_stored_is_refused() {
    let mut builder = LexiconBuilder::new();
    assert_eq!(builder.add_word("คน", 5, 5, &[]), None);
    let no_syllables = TonedReading {
        syls: Vec::new(),
        tones: Vec::new(),
        penalty: 0.0,
    };
    assert_eq!(builder.add_word("คน", 5, 5, &[no_syllables]), None);
    // One tone for each syllable, no fewer and no more.
    for tones in [Vec::new(), vec![Tone::Mid, Tone::Mid]] {
        let wrong = TonedReading {
            tones,
            ..reading("khon")
        };
        assert_eq!(builder.add_word("คน", 5, 5, &[wrong]), None);
    }
    let not_a_cost = |penalty: f32| reading_with("khon", penalty);
    assert_eq!(builder.add_word("คน", 5, 5, &[not_a_cost(f32::NAN)]), None);
    assert_eq!(
        builder.add_word("คน", 5, 5, &[not_a_cost(f32::INFINITY)]),
        None
    );
    assert_eq!(builder.add_word("", 5, 5, &[reading("khon")]), None);
    assert_eq!(builder.add_word("ค\tน", 5, 5, &[reading("khon")]), None);
    let lexicon = Lexicon::from_bytes(&builder.build()).expect("an empty lexicon");
    assert!(lexicon.is_empty());

    // A negative penalty is no penalty.
    let mut builder = LexiconBuilder::new();
    builder.add_word("คน", 5, 5, &[not_a_cost(-3.0)]);
    let lexicon = Lexicon::from_bytes(&builder.build()).expect("a lexicon");
    let penalties: Vec<f32> = lexicon.readings(WordId(0)).map(|(_, _, p)| p).collect();
    assert_eq!(penalties, [0.0]);
}

#[test]
fn pairs_that_mean_nothing_are_left_out() {
    let mut builder = small();
    let khon = builder.add_word("คน", 0, 0, &[]);
    builder.add_bigram(None, None, 5, 5);
    builder.add_bigram(khon, khon, 0, 0);
    builder.add_bigram(Some(WordId(77)), khon, 5, 5);
    builder.add_bigram(khon, Some(WordId(u32::MAX)), 5, 5);
    assert_eq!(builder.build(), small().build());
}

#[test]
fn totals_are_never_below_what_the_counts_add_up_to() {
    let mut builder = LexiconBuilder::new();
    let khon = builder.add_word("คน", 900, 400, &[reading("khon")]);
    let di = builder.add_word("ดี", 850, 300, &[reading("di:")]);
    builder.add_bigram(None, khon, 40, 9);
    builder.add_bigram(None, di, 10, 1);
    builder.add_bigram(di, None, 70, 3);
    builder.set_totals(1_000, 5_000);
    let lexicon = Lexicon::from_bytes(&builder.build()).expect("a lexicon");
    assert_eq!(
        lexicon.totals(),
        Totals {
            formal: 1_750,
            casual: 5_000
        }
    );
    assert_eq!(
        lexicon.sentences(),
        Totals {
            formal: 70,
            casual: 10
        }
    );
}

#[test]
fn bytes_that_are_not_a_lexicon_are_refused_by_name() {
    let bytes = small().build();
    assert_eq!(&bytes[..8], MAGIC);
    assert_eq!(Lexicon::from_bytes(&[]).err(), Some(LexiconError::BadMagic));
    assert_eq!(
        Lexicon::from_bytes(b"KUNCHAI").err(),
        Some(LexiconError::BadMagic)
    );
    assert_eq!(
        Lexicon::from_bytes(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0").err(),
        Some(LexiconError::BadMagic)
    );
    let mut other_version = bytes.clone();
    other_version[8..12].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
    assert_eq!(
        Lexicon::from_bytes(&other_version).err(),
        Some(LexiconError::UnsupportedVersion(FORMAT_VERSION + 1))
    );
    // A file of the format before tones is refused by its version, whatever follows it,
    // with words that say what to do.
    let mut version_one = bytes.clone();
    version_one[8..12].copy_from_slice(&1u32.to_le_bytes());
    let refused = Lexicon::from_bytes(&version_one).err();
    assert_eq!(refused, Some(LexiconError::UnsupportedVersion(1)));
    let message = refused.expect("refused").to_string();
    assert!(message.contains("format version 1"), "{message}");
    assert!(message.contains("kunchai-lexgen build"), "{message}");
    assert!(message.contains("ops/install.sh"), "{message}");
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(matches!(
        Lexicon::from_bytes(&longer),
        Err(LexiconError::Corrupt(_))
    ));
    let message = Lexicon::from_bytes(&bytes[..bytes.len() - 3])
        .err()
        .expect("a cut file is refused")
        .to_string();
    assert!(message.starts_with("lexicon file is damaged"), "{message}");
}

#[test]
fn a_file_cut_short_anywhere_is_refused() {
    let bytes = small().build();
    for length in 0..bytes.len() {
        assert!(
            Lexicon::from_bytes(&bytes[..length]).is_err(),
            "the first {length} of {} bytes were read as a lexicon",
            bytes.len()
        );
    }
}

#[test]
fn a_file_with_any_one_byte_changed_is_refused() {
    let bytes = small().build();
    for at in 0..bytes.len() {
        for change in [0x01u8, 0x10, 0x80, 0xff] {
            let mut damaged = bytes.clone();
            damaged[at] ^= change;
            assert!(
                Lexicon::from_bytes(&damaged).is_err(),
                "byte {at} changed by {change:#04x} was read as a lexicon"
            );
        }
    }
}

#[test]
fn noise_after_a_good_header_is_refused() {
    let bytes = small().build();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..2_000 {
        let mut damaged = bytes.clone();
        // Overwrite a run of bytes after the version, or all of them, with noise.
        let start = 12 + next() as usize % (damaged.len() - 12);
        let run = 1 + next() as usize % 40;
        for byte in damaged.iter_mut().skip(start).take(run) {
            *byte = next() as u8;
        }
        if damaged == bytes {
            continue;
        }
        assert!(
            Lexicon::from_bytes(&damaged).is_err(),
            "round {round}: noise at {start} for {run} bytes was read as a lexicon"
        );
    }
}

#[test]
fn the_format_is_compact() {
    // 2,000 words of two syllables and 40,000 pairs with counts as small as most real ones.
    let mut builder = LexiconBuilder::new();
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    let consonants = [
        "ก", "ข", "ค", "ง", "จ", "ช", "ด", "ต", "ท", "น", "บ", "ป", "ม", "ร",
    ];
    let mut ids = Vec::new();
    for n in 0..2_000usize {
        let letter = |place: usize| consonants[n / consonants.len().pow(place as u32) % 14];
        let text = format!("{}า{}ี{}", letter(0), letter(1), letter(2));
        let count = 1 + next(5_000) as u32;
        ids.push(builder.add_word(&text, count, count / 7, &[reading("ka:.di:")]));
    }
    for _ in 0..40_000 {
        let (prev, word) = (next(2_000) as usize, next(2_000) as usize);
        builder.add_bigram(ids[prev], ids[word], 1 + next(30) as u32, next(4) as u32);
    }
    let bytes = builder.build();
    let lexicon = Lexicon::from_bytes(&bytes).expect("a lexicon");
    let words = 2_000 * ("กาดีก".len() + 2 + 2 + 1 + 1 + 4 + 2 + 4);
    let per_pair = (bytes.len() - words) as f64 / lexicon.pair_count() as f64;
    assert!(lexicon.pair_count() > 39_000);
    assert!(
        per_pair < 4.0,
        "a pair takes {per_pair:.2} bytes; the real lexicon's pairs must fit in 12 MB"
    );
}
