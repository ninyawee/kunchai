//! The build rules, each checked on tiny in-memory sources with stand-in readers.
//!
//! The stand-ins read a toy notation: syllables like `kon`, `maa`, `pa` joined by `.` (IPA) or
//! `-` (respelling). A doubled vowel is long. `?` makes a reading fail.

use super::*;
use kunchai_core::phon::{Glide, Onset};

fn syl(text: &str) -> Option<Syl> {
    let mut rest = text;
    let onset = match rest.chars().next()? {
        'k' => Onset::K,
        'n' => Onset::N,
        'm' => Onset::M,
        'p' => Onset::P,
        't' => Onset::T,
        'r' => Onset::R,
        'l' => Onset::L,
        's' => Onset::S,
        'd' => Onset::D,
        'c' => Onset::C,
        'y' => Onset::Y,
        'a' | 'i' | 'u' | 'e' | 'o' => Onset::None,
        _ => return None,
    };
    if onset != Onset::None {
        rest = &rest[1..];
    }
    let (glide, after) = match rest.strip_prefix('l') {
        Some(after) => (Glide::L, after),
        None => (Glide::None, rest),
    };
    rest = after;
    let vowel = match rest.chars().next()? {
        'a' => Vowel::A,
        'i' => Vowel::I,
        'u' => Vowel::U,
        'e' => Vowel::E,
        'o' => Vowel::O,
        _ => return None,
    };
    let long = rest[1..].starts_with(&rest[..1]);
    rest = &rest[if long { 2 } else { 1 }..];
    let coda = match rest {
        "" => Coda::None,
        "n" => Coda::N,
        "k" => Coda::K,
        "t" => Coda::T,
        "m" => Coda::M,
        "y" => Coda::Y,
        _ => return None,
    };
    Some(Syl::new(onset, glide, vowel, long, coda))
}

/// Writes syllables back in the toy notation, joined by `.`.
fn toy(syls: &[Syl]) -> String {
    let parts: Vec<String> = syls
        .iter()
        .map(|s| {
            let onset = match s.onset() {
                Onset::None => "",
                Onset::C => "c",
                other => other.ipa(),
            };
            let vowel = s.vowel().ipa();
            let vowel = if s.is_long() {
                vowel.repeat(2)
            } else {
                vowel.to_string()
            };
            let coda = match s.coda() {
                Coda::Y => "y",
                other => other.ipa(),
            };
            format!("{onset}{}{vowel}{coda}", s.glide().ipa())
        })
        .collect();
    parts.join(".")
}

fn syls(text: &str, separator: char) -> Option<Vec<Syl>> {
    text.split(separator).map(syl).collect()
}

fn toy_ipa(ipa: &str) -> Option<Vec<Syl>> {
    syls(ipa.trim_matches('/'), '.')
}

fn toy_respelling(respelling: &str) -> Option<Vec<Syl>> {
    syls(respelling, '-')
}

fn reading(text: &str, penalty: f32) -> Reading {
    Reading {
        syls: toy_ipa(text).unwrap(),
        penalty,
    }
}

/// Rule readings for the test words; any other word has none.
fn toy_g2p(word: &str, k: usize) -> Vec<Reading> {
    let all = match word {
        "ผลิต" => vec![
            reading("pa.lit", 0.0),
            reading("plit", 0.5),
            reading("lit", 1.0),
            reading("pa.la.lit", 1.5),
            reading("pan.lit", 2.0),
        ],
        "ตามี" => vec![reading("taam", 0.0)],
        "มีตา" => vec![reading("mii.taa", 0.0)],
        "คนดีมีตา" => vec![reading("kon.dii.mii.taa", 0.0)],
        "ไข่ไก่" => vec![reading("kay.kay", 0.0)],
        // A compound with a linking syllable its pieces lack (as เสด็จพระราชดำเนิน's cha).
        "คนมีตาดี" => vec![
            reading("kon.na.mii.taa.dii", 0.0),
            reading("kon.mii.taa.dii", 0.05),
            reading("kan.mii.taa.dii", 1.0),
        ],
        "มั้ย" => vec![reading("may", 0.0)],
        "คนกม" => vec![reading("kon.kom", 0.0)],
        // Single letters read as their names, as the real g2p does.
        "ก" => vec![reading("koo", 0.0)],
        "ม" => vec![reading("moo", 0.0)],
        _ => vec![],
    };
    all.into_iter().take(k).collect()
}

const TOY: Readers = Readers {
    parse_ipa: toy_ipa,
    read_respelling: toy_respelling,
    g2p: toy_g2p,
};

#[derive(Debug, PartialEq)]
enum Call {
    Totals(u64, u64),
    Sentences(u64, u64),
    Word(String, u32, u32, Vec<(String, f32)>),
    Pair(Option<u32>, Option<u32>, u32, u32),
}

#[derive(Default)]
struct Recorder {
    calls: Vec<Call>,
    next: u32,
}

impl Sink for Recorder {
    fn add_word(
        &mut self,
        thai: &str,
        formal: u32,
        casual: u32,
        readings: &[Reading],
    ) -> Option<WordId> {
        if readings.is_empty() {
            return None;
        }
        let shown = readings.iter().map(|r| (toy(&r.syls), r.penalty)).collect();
        self.calls
            .push(Call::Word(thai.to_string(), formal, casual, shown));
        self.next += 1;
        Some(WordId(self.next - 1))
    }

    fn add_bigram(&mut self, prev: Option<WordId>, next: Option<WordId>, formal: u32, casual: u32) {
        self.calls.push(Call::Pair(
            prev.map(|w| w.0),
            next.map(|w| w.0),
            formal,
            casual,
        ));
    }

    fn set_totals(&mut self, formal: u64, casual: u64) {
        self.calls.push(Call::Totals(formal, casual));
    }

    fn set_sentences(&mut self, formal: u64, casual: u64) {
        self.calls.push(Call::Sentences(formal, casual));
    }
}

impl Recorder {
    /// Each word added, with its readings shown as `syllables@penalty`.
    fn words(&self) -> Vec<(String, Vec<String>)> {
        self.calls
            .iter()
            .filter_map(|c| match c {
                Call::Word(w, _, _, readings) => Some((
                    w.clone(),
                    readings.iter().map(|(s, p)| format!("{s}@{p}")).collect(),
                )),
                _ => None,
            })
            .collect()
    }

    fn readings_of(&self, word: &str) -> Vec<String> {
        self.words()
            .into_iter()
            .find(|(w, _)| w == word)
            .map(|(_, r)| r)
            .unwrap_or_default()
    }

    fn counts_of(&self, word: &str) -> Option<(u32, u32)> {
        self.calls.iter().find_map(|c| match c {
            Call::Word(w, f, c, _) if w == word => Some((*f, *c)),
            _ => None,
        })
    }

    fn pairs(&self) -> Vec<&Call> {
        self.calls
            .iter()
            .filter(|c| matches!(c, Call::Pair(..)))
            .collect()
    }
}

fn wikt(word: &str, respelling: &str, ipa: &str, tags: &[&str]) -> WiktionaryRow {
    WiktionaryRow {
        word: word.to_string(),
        respelling: respelling.to_string(),
        ipa: ipa.to_string(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
    }
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

fn build(sources: &Sources) -> (Recorder, Report) {
    let mut sink = Recorder::default();
    let report = run(sources, &TOY, &Settings::default(), &mut sink).unwrap();
    (sink, report)
}

#[test]
fn only_thai_candidates_with_a_reading_enter() {
    let sources = Sources {
        words: words(&["คน", "ต่างๆ", "ok", "ฮึ่ม"]),
        wiktionary: vec![wikt("คน", "คน", "/kon/", &[]), wikt("ok", "", "/ook/", &[])],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(
        sink.words(),
        [("คน".to_string(), vec!["kon@0".to_string()])]
    );
    assert_eq!(report.words_in, 2);
    assert_eq!(report.dropped, [("ฮึ่ม".to_string(), 0, 0)]);

    let bad_extra = Sources {
        extra: vec![ExtraRow {
            word: "ไป ไหน".into(),
            ..ExtraRow::default()
        }],
        ..Sources::default()
    };
    assert!(
        run(
            &bad_extra,
            &TOY,
            &Settings::default(),
            &mut Recorder::default()
        )
        .is_err()
    );
}

#[test]
fn reading_precedence() {
    let sources = Sources {
        words: words(&["มา", "ดี", "ตา", "นา"]),
        wiktionary: vec![
            // Both editions count; the same reading twice is kept once.
            wikt("มา", "มา", "/maa/", &[]),
            wikt("มา", "", "/maa/", &[]),
            wikt("มา", "ม้ะ", "/ma/", &["colloquial"]),
            // IPA unreadable: the respelling is read instead.
            wikt("ดี", "dii", "/?/", &[]),
            // Nothing readable: Volubilis takes over.
            wikt("ตา", "?", "/?/", &[]),
        ],
        volubilis: vec![
            ("มา".into(), "mo".into()),
            ("ตา".into(), "taa".into()),
            ("นา".into(), "naa".into()),
            ("นา".into(), "?".into()),
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("มา"), ["maa@0", "ma@0"]);
    assert_eq!(sink.readings_of("ดี"), ["dii@0"]);
    assert_eq!(sink.readings_of("ตา"), ["taa@0"]);
    assert_eq!(sink.readings_of("นา"), ["naa@0"]);
    assert_eq!(report.by_source[&Source::Wiktionary], 2);
    assert_eq!(report.by_source[&Source::Volubilis], 2);
    // ม้ะ is unreadable in the toy notation but its IPA was read; ตา's row and one of นา's
    // Volubilis rows were not.
    assert_eq!(report.unreadable_rows, 2);
}

#[test]
fn extra_readings_join_the_dictionary_and_stand_alone() {
    let sources = Sources {
        words: words(&["มา"]),
        wiktionary: vec![wikt("มา", "", "/maa/", &[])],
        extra: vec![
            ExtraRow {
                word: "มา".into(),
                ipa: "/ma/".into(),
                formal: 0,
                casual: 5,
            },
            ExtraRow {
                word: "ป่ะ".into(),
                ipa: "/pa/".into(),
                formal: 1,
                casual: 50,
            },
            ExtraRow {
                word: "มั้ย".into(),
                ipa: String::new(),
                formal: 0,
                casual: 9,
            },
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("มา"), ["maa@0", "ma@0"]);
    assert_eq!(sink.readings_of("ป่ะ"), ["pa@0"]);
    assert_eq!(sink.readings_of("มั้ย"), ["may@0"]);
    assert_eq!(sink.counts_of("ป่ะ"), Some((1, 50)));
    assert_eq!(sink.counts_of("มา"), Some((0, 5)));
    assert_eq!(report.by_source[&Source::Extra], 1);
    assert_eq!(report.by_source[&Source::Rules], 1);
    assert_eq!(sink.calls[0], Call::Totals(1, 64));

    let unreadable = Sources {
        extra: vec![ExtraRow {
            word: "ป่ะ".into(),
            ipa: "/?/".into(),
            formal: 0,
            casual: 0,
        }],
        ..Sources::default()
    };
    let err = run(
        &unreadable,
        &TOY,
        &Settings::default(),
        &mut Recorder::default(),
    );
    assert!(err.unwrap_err().contains("ป่ะ"));
}

#[test]
fn bound_forms_are_removed() {
    let sources = Sources {
        words: words(&["คน", "ดี", "ตา", "นา"]),
        wiktionary: vec![
            wikt("คน", "คน", "/kon/", &[]),
            wikt("คน", "คน-นะ-", "/kon.na./", &["bound"]),
            wikt("ดี", "ดี-", "/dii.ya/", &[]),
            wikt("ดี", "", "/dii/", &[]),
            wikt("ตา", "ตา", "/taa.ta./", &[]),
            wikt("ตา", "", "/taa/", &[]),
            wikt("นา", "", "/naa.na/", &["poetic", "bound"]),
        ],
        ..Sources::default()
    };
    let (sink, _) = build(&sources);
    assert_eq!(sink.readings_of("คน"), ["kon@0"]);
    assert_eq!(sink.readings_of("ดี"), ["dii@0"]);
    assert_eq!(sink.readings_of("ตา"), ["taa@0"]);
    assert!(sink.readings_of("นา").is_empty());
}

#[test]
fn composition_from_dictionary_words() {
    let sources = Sources {
        words: words(&["ไข่", "ไก่", "ไข่ไก่", "มี", "ตา", "มีตา", "ตามี", "ก", "กตา"]),
        wiktionary: vec![
            wikt("ไข่", "", "/kay/", &[]),
            wikt("ไก่", "", "/kay/", &[]),
            wikt("มี", "", "/mii/", &[]),
            wikt("มี", "", "/mi/", &[]),
            wikt("ตา", "", "/taa/", &[]),
            wikt("ก", "", "/koo/", &[]),
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("ไข่ไก่"), ["kay.kay@0"]);
    // Every combination of the pieces' readings.
    assert_eq!(sink.readings_of("มีตา"), ["mii.taa@0", "mi.taa@0"]);
    // One written syllable by rule: never split, read by rule.
    assert_eq!(sink.readings_of("ตามี"), ["taam@0"]);
    // A one-character piece is not used.
    assert!(sink.readings_of("กตา").is_empty());
    assert_eq!(report.by_source[&Source::Composed], 2);
    assert_eq!(report.by_source[&Source::Rules], 1);
}

#[test]
fn composition_takes_the_fewest_pieces_and_loses_to_rules_when_dearer() {
    let mut dictionary = BTreeMap::new();
    for w in ["ab", "abcd", "cd", "ef", "cdef"] {
        dictionary.insert(w.to_string(), vec![reading("ka", 0.0)]);
    }
    assert_eq!(split("abcdef", &dictionary), Some(vec![(0, 2), (2, 6)]));
    assert_eq!(split("abcd", &dictionary), Some(vec![(0, 2), (2, 4)]));
    assert_eq!(split("abc", &dictionary), None);

    // Four pieces cost three joins, more than a rule reading.
    let sources = Sources {
        words: words(&["คน", "ดี", "มี", "ตา", "คนดีมีตา"]),
        wiktionary: ["คน", "ดี", "มี", "ตา"]
            .iter()
            .map(|w| wikt(w, "", "/ka/", &[]))
            .collect(),
        ..Sources::default()
    };
    let (sink, _) = build(&sources);
    assert_eq!(sink.readings_of("คนดีมีตา"), ["kon.dii.mii.taa@0"]);
    let cheap_joins = Settings {
        join_cost: 0.5,
        ..Settings::default()
    };
    let mut sink = Recorder::default();
    run(&sources, &TOY, &cheap_joins, &mut sink).unwrap();
    assert_eq!(sink.readings_of("คนดีมีตา"), ["ka.ka.ka.ka@0"]);
}

#[test]
fn many_long_pieces_still_compose() {
    // คนดีมีตา stands in for a long compound: with every piece counted long (two characters
    // here, three by default), four pieces beat the rule reading.
    let sources = Sources {
        words: words(&["คน", "ดี", "มี", "ตา", "คนดีมีตา"]),
        wiktionary: ["คน", "ดี", "มี", "ตา"]
            .iter()
            .map(|w| wikt(w, "", "/ka/", &[]))
            .collect(),
        ..Sources::default()
    };
    let long_pieces = Settings {
        long_piece_chars: 2,
        ..Settings::default()
    };
    let mut sink = Recorder::default();
    let report = run(&sources, &TOY, &long_pieces, &mut sink).unwrap();
    assert_eq!(sink.readings_of("คนดีมีตา"), ["ka.ka.ka.ka@0"]);
    assert_eq!(report.by_source.get(&Source::Rules), None);
}

#[test]
fn composed_compounds_keep_the_rules_linking_syllables() {
    // The pieces read kon, mii, taa, dii; the compound is said kon.na.mii.taa.dii. The
    // composed reading comes first, the rule reading that only adds the linking na is kept,
    // and the rule reading that changes a vowel is not.
    let sources = Sources {
        words: words(&["คน", "มี", "ตา", "ดี", "คนมีตาดี"]),
        wiktionary: vec![
            wikt("คน", "", "/kon/", &[]),
            wikt("มี", "", "/mii/", &[]),
            wikt("ตา", "", "/taa/", &[]),
            wikt("ดี", "", "/dii/", &[]),
        ],
        ..Sources::default()
    };
    let long_pieces = Settings {
        long_piece_chars: 2,
        ..Settings::default()
    };
    let mut sink = Recorder::default();
    run(&sources, &TOY, &long_pieces, &mut sink).unwrap();
    assert_eq!(
        sink.readings_of("คนมีตาดี"),
        ["kon.mii.taa.dii@0", "kon.na.mii.taa.dii@0"]
    );
}

#[test]
fn rules_keep_only_short_a_alternatives() {
    let sources = Sources {
        words: words(&["ผลิต"]),
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(
        sink.readings_of("ผลิต"),
        ["pa.lit@0", "lit@1", "pa.la.lit@1.5"]
    );
    assert_eq!(report.by_source[&Source::Rules], 1);

    let s = |t: &str| toy_ipa(t).unwrap();
    assert!(differs_by_short_a(&s("pon.may"), &s("pon.la.may")));
    assert!(differs_by_short_a(&s("pa.lit"), &s("lit")));
    assert!(differs_by_short_a(&s("ka.ma.lo"), &s("lo")));
    assert!(!differs_by_short_a(&s("pa.lit"), &s("pa.lit")));
    assert!(!differs_by_short_a(&s("pa.lit"), &s("pak.pa.lit")));
    assert!(!differs_by_short_a(&s("pa.lit"), &s("paa.pa.lit")));
    assert!(!differs_by_short_a(&s("pa.lit"), &s("pi.pa.lit")));
    assert!(!differs_by_short_a(&s("pa.lit"), &s("la.lit")));
}

fn counted_sources() -> Sources {
    Sources {
        words: words(&["คน", "ดี", "มา"]),
        wiktionary: vec![
            wikt("คน", "", "/kon/", &[]),
            wikt("ดี", "", "/dii/", &[]),
            wikt("มา", "", "/maa/", &[]),
        ],
        formal: Counts {
            words: vec![
                ("คน".into(), 100),
                ("ดี".into(), 40),
                ("เป้น".into(), 7),
                ("ทีวี".into(), 3),
            ],
            pairs: vec![
                (None, Some("คน".into()), 30),
                (Some("คน".into()), Some("ดี".into()), 12),
                (Some("ดี".into()), None, 11),
                (Some("คน".into()), Some("เป้น".into()), 50),
                (None, None, 90),
            ],
            ..Counts::default()
        },
        casual: Counts {
            words: vec![("คน".into(), 20), ("มา".into(), 9), ("ป่ะ".into(), 4)],
            pairs: vec![
                (None, Some("คน".into()), 2),
                (Some("มา".into()), None, 1),
                (Some("คน".into()), Some("มา".into()), 3),
            ],
            ..Counts::default()
        },
        ..Sources::default()
    }
}

#[test]
fn counts_only_for_lexicon_words() {
    let (sink, report) = build(&counted_sources());
    assert_eq!(sink.counts_of("คน"), Some((100, 20)));
    assert_eq!(sink.counts_of("ดี"), Some((40, 0)));
    assert_eq!(sink.counts_of("มา"), Some((0, 9)));
    assert_eq!(sink.counts_of("เป้น"), None);
    assert_eq!(sink.calls[0], Call::Totals(150, 33));
    assert_eq!((report.formal_covered, report.formal_total), (140, 150));
    assert_eq!((report.casual_covered, report.casual_total), (29, 33));
}

#[test]
fn unlisted_tokens_count_in_the_totals_and_sentences_pass_through() {
    let mut sources = counted_sources();
    sources.formal.rest = 1000;
    sources.formal.sentences = 70;
    sources.casual.sentences = 8;
    let (sink, report) = build(&sources);
    assert_eq!(sink.calls[0], Call::Totals(1150, 33));
    assert_eq!(sink.calls[1], Call::Sentences(70, 8));
    assert_eq!((report.formal_covered, report.formal_total), (140, 1150));
}

#[test]
fn pairs_after_a_boosted_word_grow_with_it() {
    let mut sources = counted_sources();
    // คน: casual 20 in the corpus, 60 more from extra.tsv, so its casual pairs grow 4 times;
    // its formal count is not boosted and its formal pairs stay.
    sources.extra = vec![ExtraRow {
        word: "คน".into(),
        casual: 60,
        ..ExtraRow::default()
    }];
    let (sink, _) = build(&sources);
    assert_eq!(sink.counts_of("คน"), Some((100, 80)));
    let pairs = sink.pairs();
    // Ids: คน 0, ดี 1, มา 2. (คน, มา) was 3 casual; the boundary pair before คน is not after it.
    assert!(
        pairs.contains(&&Call::Pair(Some(0), Some(2), 0, 12)),
        "{pairs:?}"
    );
    assert!(
        pairs.contains(&&Call::Pair(None, Some(0), 30, 2)),
        "{pairs:?}"
    );
    assert!(
        pairs.contains(&&Call::Pair(Some(0), Some(1), 12, 0)),
        "{pairs:?}"
    );
}

#[test]
fn a_huge_pair_after_a_boosted_word_saturates() {
    let mut sources = counted_sources();
    sources.extra = vec![ExtraRow {
        word: "คน".into(),
        casual: 60,
        ..ExtraRow::default()
    }];
    sources.casual.pairs[2].2 = u64::MAX / 2;
    let (sink, _) = build(&sources);
    assert!(
        sink.pairs()
            .contains(&&Call::Pair(Some(0), Some(2), 0, u32::MAX)),
        "{:?}",
        sink.pairs()
    );
}

#[test]
fn pairs_are_thresholded_and_keep_boundaries() {
    let high = Settings {
        min_formal_pair: 12,
        min_casual_pair: 2,
        ..Settings::default()
    };
    let mut sink = Recorder::default();
    let report = run(&counted_sources(), &TOY, &high, &mut sink).unwrap();
    // Ids follow byte order: คน 0, ดี 1, มา 2.
    assert_eq!(
        sink.pairs(),
        [
            &Call::Pair(None, Some(0), 30, 2),
            &Call::Pair(Some(0), Some(1), 12, 0),
            &Call::Pair(Some(0), Some(2), 0, 3),
        ]
    );
    assert_eq!(
        (report.formal_pairs, report.casual_pairs, report.pairs),
        (2, 2, 3)
    );
    let low = Settings {
        min_formal_pair: 11,
        min_casual_pair: 1,
        ..Settings::default()
    };
    let mut sink = Recorder::default();
    run(&counted_sources(), &TOY, &low, &mut sink).unwrap();
    assert!(sink.pairs().contains(&&Call::Pair(Some(1), None, 11, 0)));
    assert!(sink.pairs().contains(&&Call::Pair(Some(2), None, 0, 1)));
}

#[test]
fn same_sources_in_any_order_give_the_same_calls() {
    let sources = counted_sources();
    let (first, _) = build(&sources);
    let (again, _) = build(&sources);
    assert_eq!(first.calls, again.calls);

    let mut shuffled = sources.clone();
    shuffled.words.reverse();
    shuffled.wiktionary.reverse();
    shuffled.formal.words.reverse();
    shuffled.formal.pairs.reverse();
    shuffled.casual.pairs.reverse();
    let (other, _) = build(&shuffled);
    assert_eq!(first.calls, other.calls);
}

#[test]
fn report_lists_the_most_frequent_dropped_words() {
    let sources = Sources {
        words: words(&["ฮึ่ม", "อึ๋ย", "คน"]),
        wiktionary: vec![wikt("คน", "", "/kon/", &[])],
        formal: Counts {
            words: vec![("ฮึ่ม".into(), 3), ("อึ๋ย".into(), 1)],
            pairs: vec![],
            ..Counts::default()
        },
        casual: Counts {
            words: vec![("อึ๋ย".into(), 5)],
            pairs: vec![],
            ..Counts::default()
        },
        ..Sources::default()
    };
    let (_, report) = build(&sources);
    assert_eq!(
        report.dropped,
        [("อึ๋ย".to_string(), 1, 5), ("ฮึ่ม".to_string(), 3, 0)]
    );
    let text = report.render(1234);
    assert!(text.contains("words dropped for having no reading: 2"));
    assert!(text.contains("from wiktionary: 1"));
    assert!(text.contains("output: 1234 bytes"));
}

#[test]
fn an_abbreviation_without_dots_needs_a_dictionary_reading() {
    // มั้ย stands in for กค: the rules could read it, but words.tsv marks it as an
    // abbreviation that lost its dots, and no dictionary reads it.
    let mut sources = Sources {
        words: words(&["มั้ย", "คน"]),
        abbreviations: ["มั้ย".to_string(), "คน".to_string()].into(),
        wiktionary: vec![wikt("คน", "", "/kon/", &[])],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("มั้ย"), Vec::<String>::new());
    assert_eq!(report.dropped_abbreviations, ["มั้ย"]);
    // คน is also marked, but a dictionary reads it: it stays.
    assert_eq!(sink.readings_of("คน"), ["kon@0"]);
    // Not marked, the rules read it.
    sources.abbreviations.clear();
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("มั้ย"), ["may@0"]);
    assert!(report.dropped_abbreviations.is_empty());
}

#[test]
fn a_word_seen_only_in_bound_forms_is_not_a_word() {
    let sources = Sources {
        words: words(&["ตามี", "มั้ย"]),
        wiktionary: vec![
            wikt("ตามี", "ตา-มี-", "/taa.mii./", &["bound"]),
            // มั้ย has a bound row and a free one: it keeps the free one.
            wikt("มั้ย", "", "/may/", &[]),
            wikt("มั้ย", "", "/may.ya./", &["bound"]),
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("ตามี"), Vec::<String>::new());
    assert_eq!(report.dropped_bound, ["ตามี"]);
    assert_eq!(sink.readings_of("มั้ย"), ["may@0"]);
}

#[test]
fn letter_name_readings_cost_more() {
    let sources = Sources {
        words: words(&["กม", "คนกม"]),
        wiktionary: vec![
            wikt("กม", "", "/kom/", &[]),
            wikt("กม", "", "/koo.moo/", &[]),
            wikt("คน", "", "/kon/", &[]),
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("กม"), ["kom@0", "koo.moo@12"]);
    assert_eq!(report.letter_name_words, ["กม"]);
}

#[test]
fn a_word_read_only_by_letter_names_is_no_piece() {
    // กม stands in for สต: its only reading is its letters' names, so คนกม (สตรีม) is read
    // by rule, not as kon.koo.moo.
    let sources = Sources {
        words: words(&["กม", "คน", "คนกม"]),
        wiktionary: vec![
            wikt("กม", "", "/koo.moo/", &[]),
            wikt("คน", "", "/kon/", &[]),
        ],
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("กม"), ["koo.moo@12"]);
    assert_eq!(sink.readings_of("คนกม"), ["kon.kom@0"]);
    assert_eq!(report.by_source[&Source::Rules], 1);
}

#[test]
fn a_word_in_extra_is_never_dropped_as_an_abbreviation_or_bound_form() {
    // มั้ย is marked an abbreviation, ตามี has only a bound row; extra.tsv lists both without
    // a reading, so both are words, read by rule, and their added counts are covered.
    let sources = Sources {
        words: words(&["มั้ย", "ตามี"]),
        abbreviations: ["มั้ย".to_string()].into(),
        wiktionary: vec![wikt("ตามี", "ตา-มี-", "/taa.mii./", &["bound"])],
        extra: ["มั้ย", "ตามี"]
            .iter()
            .map(|w| ExtraRow {
                word: w.to_string(),
                casual: 100,
                ..ExtraRow::default()
            })
            .collect(),
        ..Sources::default()
    };
    let (sink, report) = build(&sources);
    assert_eq!(sink.readings_of("มั้ย"), ["may@0"]);
    assert_eq!(sink.readings_of("ตามี"), ["taam@0"]);
    assert!(report.dropped_abbreviations.is_empty());
    assert!(report.dropped_bound.is_empty());
    assert_eq!((report.casual_covered, report.casual_total), (200, 200));
}

#[test]
fn added_counts_of_a_dropped_word_are_not_covered() {
    // ฮึ่ม has no reading at all: its extra count is in the total but not covered.
    let sources = Sources {
        extra: vec![ExtraRow {
            word: "ฮึ่ม".into(),
            casual: 100,
            ..ExtraRow::default()
        }],
        ..Sources::default()
    };
    let (_, report) = build(&sources);
    assert_eq!((report.casual_covered, report.casual_total), (0, 100));
}

#[test]
fn counts_made_for_other_candidates_are_reported() {
    let mut sources = counted_sources();
    let (_, report) = build(&sources);
    // No fingerprint at all: both registers are stale.
    assert_eq!(report.stale_counts, ["formal", "casual"]);
    let fingerprint = crate::candidates::fingerprint(["คน", "ดี", "มา"]);
    sources.formal.candidates = Some(fingerprint);
    sources.casual.candidates = Some(fingerprint);
    let (_, report) = build(&sources);
    assert!(report.stale_counts.is_empty());
    assert!(!report.render(0).contains("WARNING"));
    // A word added to extra.tsv after the snapshots were made.
    sources.extra.push(ExtraRow {
        word: "ณ".into(),
        ..ExtraRow::default()
    });
    let (_, report) = build(&sources);
    assert_eq!(report.stale_counts, ["formal", "casual"]);
    assert!(
        report
            .render(0)
            .contains("WARNING: the formal and casual count snapshots")
    );
}
