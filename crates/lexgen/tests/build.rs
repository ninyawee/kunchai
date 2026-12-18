//! The data domain's check (REPO.md): building the lexicon from the committed snapshots gives
//! the same bytes twice, and the file stays under the spec's 12 MB. It goes through the
//! library, as a test in another crate would.

use kunchai_lexgen::{Settings, build_lexicon, write_lexicon};
use std::path::PathBuf;

fn sources() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/sources")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn a_second_build_gives_the_same_bytes() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lexicon-first.bin");
    let out = out.to_string_lossy();
    let settings = Settings::default();
    let (report, size) = write_lexicon(&sources(), &out, &settings).expect("the first build");
    let first = std::fs::read(&*out).expect("the first build was written");
    assert_eq!(first.len(), size);
    let (again, second) = build_lexicon(&sources(), &settings).expect("the second build");
    assert_eq!(report, again, "the two builds report differently");
    assert!(
        report.stale_counts.is_empty(),
        "the {:?} count snapshots were made for other words than words.tsv and extra.tsv hold; make them again as data/SOURCES.md says",
        report.stale_counts
    );
    assert!(first == second, "the two builds give different bytes");
    assert!(
        size < 12_000_000,
        "lexicon.bin is {size} bytes; docs/spec.md caps it at 12 MB"
    );
}

#[test]
fn formal_pairs_seen_five_times_are_kept() {
    use kunchai_core::lexicon::Lexicon;
    let (_, bytes) = build_lexicon(&sources(), &Settings::default()).expect("the build");
    let lexicon = Lexicon::from_bytes(&bytes).expect("the lexicon loads");
    let id = |word: &str| {
        lexicon
            .find(word)
            .unwrap_or_else(|| panic!("{word} is a word"))
    };
    // หนัก ไหม is seen 6 times in the Thai National Corpus; the user's example
    // `ngannakmai` (งานหนักไหม) needs it.
    let pair = lexicon.pair(Some(id("หนัก")), Some(id("ไหม")));
    assert_eq!(pair.formal, 6, "หนัก ไหม is not kept");
}

#[test]
fn chat_and_profane_words_are_words_with_their_counts() {
    use kunchai_core::lexicon::Lexicon;
    let (_, bytes) = build_lexicon(&sources(), &Settings::default()).expect("the build");
    let lexicon = Lexicon::from_bytes(&bytes).expect("the lexicon loads");
    // Common in chat (VISTEC counts in brackets), missing from words_th, added by hand in
    // extra.tsv; their counts come from the corpus.
    for (word, casual) in [("แม่ง", 1342), ("สัส", 440), ("ฟิน", 296), ("ทวิต", 1028)]
    {
        let id = lexicon
            .find(word)
            .unwrap_or_else(|| panic!("{word} is not a word"));
        assert_eq!(lexicon.counts(id).casual, casual, "{word}");
        assert!(
            lexicon.readings(id).next().is_some(),
            "{word} has no reading"
        );
    }
    // A whole phrase is not a word just because an example uses it.
    assert!(lexicon.find("โรคปลายประสาท").is_none());
    // An abbreviation that lost its dots, and a bound form, are not words.
    assert!(lexicon.find("กค").is_none());
    assert!(lexicon.find("อุป").is_none());
    assert!(lexicon.find("รอ").is_some());
}

/// The word's readings, as `syllables@penalty`.
fn readings_of(lexicon: &kunchai_core::lexicon::Lexicon, word: &str) -> Vec<String> {
    let id = lexicon
        .find(word)
        .unwrap_or_else(|| panic!("{word} is not a word"));
    lexicon
        .readings(id)
        .map(|(syls, _, penalty)| format!("{}@{penalty}", kunchai_core::phon::show(syls)))
        .collect()
}

/// The word's readings, each as the tone digits of its syllables: `04` is mid, rising.
fn tones_of(lexicon: &kunchai_core::lexicon::Lexicon, word: &str) -> Vec<String> {
    let id = lexicon
        .find(word)
        .unwrap_or_else(|| panic!("{word} is not a word"));
    lexicon
        .readings(id)
        .map(|(_, tones, _)| tones.iter().map(|t| char::from(b'0' + t.id())).collect())
        .collect()
}

#[test]
fn every_reading_has_its_tones_from_the_best_source_that_has_them() {
    use kunchai_core::lexicon::Lexicon;
    let (report, bytes) = build_lexicon(&sources(), &Settings::default()).expect("the build");
    let lexicon = Lexicon::from_bytes(&bytes).expect("the lexicon loads");
    // From Wiktionary's IPA: the tone a word is said with, not the one it is written with.
    for (word, tones) in [
        ("มา", &["0"][..]),
        ("ม้า", &["3"]),
        ("หมา", &["4"]),
        ("ใหม่", &["1"]),
        ("ไม่", &["2"]),
        ("รัก", &["3"]),
        ("มาก", &["2"]),
        ("หก", &["1"]),
        ("คะ", &["3"]),
        ("น้ำ", &["3", "3"]),
        ("อนาคต", &["103"]),
        ("หนังสือ", &["44"]),
        // Said two ways that differ only in tone: two readings.
        ("เขา", &["4", "3"]),
        ("ไหม", &["4", "3"]),
        ("ฉัน", &["4", "3"]),
        ("ค่ะ", &["2", "1"]),
        // Written by hand in extra.tsv.
        ("ป้ะ", &["3"]),
        ("เด๋ว", &["4"]),
        // Read by rule, from a row of extra.tsv with no reading.
        ("ป่ะ", &["1"]),
        // Composed from dictionary words, with their tones.
        ("ปลายประสาท", &["011"]),
    ] {
        assert_eq!(tones_of(&lexicon, word), tones, "{word}");
    }
    // Every reading has tones, and nearly all come from a source and not from the fallback.
    use kunchai_lexgen::ToneSource;
    let total: usize = report.tones_by_source.values().sum();
    assert_eq!(total, lexicon.reading_count());
    let unknown = report.tones_by_source.get(&ToneSource::Unknown);
    assert_eq!(unknown, None, "readings with no tone source");
    let from = |source: ToneSource| report.tones_by_source.get(&source).copied().unwrap_or(0);
    assert!(from(ToneSource::WiktionaryIpa) > 22_000, "{report:?}");
    assert!(from(ToneSource::VolubilisRespelling) > 11_000);
    assert!(from(ToneSource::Parts) > 18_000);
    assert!(from(ToneSource::Rules) > 20_000);
    assert!(report.tone_variants > 400, "{}", report.tone_variants);
}

#[test]
fn composed_compounds_keep_their_linking_syllables() {
    use kunchai_core::lexicon::Lexicon;
    let (_, bytes) = build_lexicon(&sources(), &Settings::default()).expect("the build");
    let lexicon = Lexicon::from_bytes(&bytes).expect("the lexicon loads");
    // ราช alone is raːt; inside these compounds it is said raːt.t͡ɕʰa, as `sadetpraratchadamnoen`
    // types it. Composing from the pieces alone loses the cha.
    for (word, said) in [
        ("เสด็จพระราชดำเนิน", "sa.det.pʰra.raːt.t͡ɕʰa.dam.nɤːn@0"),
        ("แปรพระราชฐาน", "prɛː.pʰra.raːt.t͡ɕʰa.tʰaːn@0"),
    ] {
        let readings = readings_of(&lexicon, word);
        assert!(readings.iter().any(|r| r == said), "{word}: {readings:?}");
    }
}

#[test]
fn letter_names_are_not_pieces_of_longer_words() {
    use kunchai_core::lexicon::Lexicon;
    let (_, bytes) = build_lexicon(&sources(), &Settings::default()).expect("the build");
    let lexicon = Lexicon::from_bytes(&bytes).expect("the lexicon loads");
    // สต and สห are read only as their letters' names (สอ-ตอ, สอ-หอ): สตรีม and สหศึกษา are
    // read by rule instead of being composed from them.
    assert_eq!(readings_of(&lexicon, "สตรีม"), ["sa.triːm@0"]);
    assert_eq!(readings_of(&lexicon, "สหศึกษา")[0], "sa.ha.sɯk.saː@0");
}
