//! The Thai readers against the Wiktionary pronunciation snapshot in `data/sources`.
//!
//! Run with `--nocapture` to see every measured number.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use kunchai_core::phon::{Syl, show};
use kunchai_core::thai::{g2p, parse_ipa, read_respelling};

/// One row of `data/sources/wiktionary.tsv`.
struct Row {
    word: String,
    edition: String,
    n: u32,
    respelling: String,
    ipa: String,
    tags: String,
}

impl Row {
    fn has_tag(&self, tag: &str) -> bool {
        self.tags.split(',').any(|t| t == tag)
    }
}

fn rows() -> Vec<Row> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/sources/wiktionary.tsv");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("word\tedition\tn\trespelling\tipa\ttags"),
        "unexpected header in {}",
        path.display()
    );
    let rows: Vec<Row> = lines
        .map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            assert_eq!(cells.len(), 6, "row without six cells: {line:?}");
            Row {
                word: cells[0].to_string(),
                edition: cells[1].to_string(),
                n: cells[2]
                    .parse()
                    .unwrap_or_else(|_| panic!("row without a number: {line:?}")),
                respelling: cells[3].to_string(),
                ipa: cells[4].to_string(),
                tags: cells[5].to_string(),
            }
        })
        .collect();
    assert!(rows.len() > 40_000, "only {} rows", rows.len());
    rows
}

/// The syllables with vowel length dropped, for comparisons that ignore it.
fn loose(syls: &[Syl]) -> Vec<Syl> {
    syls.iter().map(|syl| syl.with_long(false)).collect()
}

fn percent(part: usize, whole: usize) -> f64 {
    100.0 * part as f64 / whole as f64
}

/// What names a row: word, edition and number.
type RowKey = (&'static str, &'static str, u32);

/// Rows whose IPA `parse_ipa` rightly refuses, grouped by reason.
const UNREADABLE_IPA: &[(&str, &[RowKey])] = &[
    (
        "written by hand with tones as accents and syllables run together or spaced",
        &[
            ("คงคาเดือด", "th", 0),
            ("คชกรรม", "th", 0),
            ("คชส่าน", "th", 0),
            ("คชาชาติ", "th", 0),
            ("คชาธาร", "th", 0),
            ("คณะองคมนตรี", "th", 0),
            ("คดกริช", "th", 0),
            ("คดซ่าง", "th", 0),
            ("คดสร้าง", "th", 0),
            ("คดีมโนสาเร่", "th", 0),
            ("คดีอนาถา", "th", 0),
            ("คติชาวบ้าน", "th", 0),
            ("ฆ่าล้างโคตร", "th", 0),
            ("ดิเรก", "th", 0),
            ("ทางเก็บ", "th", 0),
            ("นางเกล็ด", "th", 0),
            ("บ้านช่องห้องหอ", "th", 0),
            ("มหาภิเนษกรมณ์", "th", 0),
            ("รณ", "th", 0),
            ("ศึกสงคราม", "th", 0),
            ("หญิงโสด", "th", 0),
            ("หัวเกษียน", "th", 0),
            ("อาหนี", "th", 0),
            ("เกสรทั้งห้า", "th", 0),
            ("เกาสมอ", "th", 0),
            ("เมียเก็บ", "th", 0),
            ("เรียงรัน", "th", 0),
            ("ไฮโดรเจนเพอร์ออกไซด์", "th", 0),
        ],
    ),
    (
        "two transcriptions in one field, or two words joined by +",
        &[
            ("จรจรัล", "th", 0),
            ("ประกาศนียบัตร", "th", 0),
            ("หลานตา", "th", 0),
            ("หลานปู่", "th", 0),
        ],
    ),
    (
        "a vowel fragment between hyphens, not a word",
        &[
            ("ฤๅ", "th", 2),
            ("ฤๅ", "th", 3),
            ("ฦๅ", "th", 2),
            ("ฦๅ", "th", 3),
        ],
    ),
    (
        "template debris after the transcription",
        &[("การมุ่งหน้า", "th", 0)],
    ),
    (
        "an unsegmented respelling upstream gave a final no Thai syllable has",
        &[
            ("ขนมดอกจอก", "en", 0),
            ("ขนมดอกบัว", "en", 0),
            ("ข้าวหมกไก่", "en", 0),
            ("ลูกไม้หล่นไม่ไกลต้น", "en", 0),
        ],
    ),
];

#[test]
fn parse_ipa_reads_every_transcription_but_the_listed_ones() {
    let rows = rows();
    let excluded: HashSet<(&str, &str, u32)> = UNREADABLE_IPA
        .iter()
        .flat_map(|(_, list)| list.iter().copied())
        .collect();
    let mut total = 0;
    let mut unread: HashSet<(&str, &str, u32)> = HashSet::new();
    let mut surprises = Vec::new();
    for row in rows.iter().filter(|row| !row.ipa.is_empty()) {
        total += 1;
        if parse_ipa(&row.ipa).is_none() {
            let key = (row.word.as_str(), row.edition.as_str(), row.n);
            unread.insert(key);
            if !excluded.contains(&key) {
                surprises.push(format!(
                    "{} {} {} {}",
                    row.word, row.edition, row.n, row.ipa
                ));
            }
        }
    }
    println!("parse_ipa: {total} transcriptions, {} unread", unread.len());
    assert!(
        surprises.is_empty(),
        "unread and not listed: {surprises:#?}"
    );
    let stale: Vec<_> = excluded.difference(&unread).collect();
    assert!(stale.is_empty(), "listed but readable or gone: {stale:?}");
    assert_eq!(unread.len(), 41, "the exclusion list has 41 rows");
    assert!(total > 47_000, "only {total} transcriptions");
}

#[test]
fn read_respelling_agrees_with_parse_ipa() {
    let rows = rows();
    let (mut total, mut exact, mut ignoring_length, mut unread) = (0, 0, 0, 0);
    for row in &rows {
        if row.ipa.is_empty() || row.respelling.is_empty() || row.has_tag("approximate") {
            continue;
        }
        let Some(from_ipa) = parse_ipa(&row.ipa) else {
            continue;
        };
        total += 1;
        match read_respelling(&row.respelling) {
            None => unread += 1,
            Some(from_respelling) => {
                exact += usize::from(from_respelling == from_ipa);
                ignoring_length += usize::from(loose(&from_respelling) == loose(&from_ipa));
            }
        }
    }
    println!(
        "read_respelling: {total} rows with both; same sounds {exact} ({:.3}%); \
         same ignoring length {ignoring_length} ({:.3}%); unread {unread}",
        percent(exact, total),
        percent(ignoring_length, total),
    );
    assert!(total > 47_000, "only {total} rows to compare");
    assert!(
        percent(exact, total) >= 99.9,
        "agreement {:.3}% is under 99.9%",
        percent(exact, total)
    );
}

/// Hits and misses of `g2p` on one set of words.
#[derive(Default)]
struct Score {
    words: usize,
    top1: usize,
    top3: usize,
    top1_exact: usize,
    top3_exact: usize,
    unread: usize,
}

impl Score {
    fn add(&mut self, word: &str, gold: &[Syl]) {
        let readings = g2p(word, 3);
        let gold_loose = loose(gold);
        self.words += 1;
        self.unread += usize::from(readings.is_empty());
        if let Some(first) = readings.first() {
            self.top1 += usize::from(loose(&first.syls) == gold_loose);
            self.top1_exact += usize::from(first.syls == gold);
        }
        self.top3 += usize::from(readings.iter().any(|r| loose(&r.syls) == gold_loose));
        self.top3_exact += usize::from(readings.iter().any(|r| r.syls == gold));
    }

    fn print(&self, name: &str) {
        println!(
            "g2p {name}: {} words; top-1 {:.2}% (with length {:.2}%); \
             top-3 {:.2}% (with length {:.2}%); no reading {}",
            self.words,
            percent(self.top1, self.words),
            percent(self.top1_exact, self.words),
            percent(self.top3, self.words),
            percent(self.top3_exact, self.words),
            self.unread,
        );
    }
}

/// The gates of docs/spec.md are 88, 94, 96 and 85; these are one point under what the rules
/// measure (89.96, 96.25, 97.84 and 90.67).
const GATE_TOP1: f64 = 88.9;
const GATE_TOP3: f64 = 95.2;
const GATE_SHORT_WORDS: f64 = 96.8;
const GATE_THAI_EDITION_ONLY: f64 = 89.6;

#[test]
fn g2p_meets_its_gates() {
    let rows = rows();
    let english_words: HashSet<&str> = rows
        .iter()
        .filter(|row| row.edition == "en")
        .map(|row| row.word.as_str())
        .collect();
    let mut english = Score::default();
    let mut short = Score::default();
    let mut thai_only = Score::default();
    let mut unreadable_gold = 0;
    for row in rows
        .iter()
        .filter(|row| row.n == 0 && !row.has_tag("bound"))
    {
        let english_row = row.edition == "en";
        if !english_row && english_words.contains(row.word.as_str()) {
            continue;
        }
        let Some(gold) = parse_ipa(&row.ipa) else {
            unreadable_gold += 1;
            continue;
        };
        if english_row {
            english.add(&row.word, &gold);
            if gold.len() <= 2 {
                short.add(&row.word, &gold);
            }
        } else {
            thai_only.add(&row.word, &gold);
        }
    }
    english.print("English edition");
    short.print("English edition, one or two syllables");
    thai_only.print("Thai edition only");
    println!("g2p: {unreadable_gold} first rows left out: no transcription, or an unreadable one");
    assert!(english.words > 17_000 && thai_only.words > 16_000);

    let gates = [
        ("top-1", percent(english.top1, english.words), GATE_TOP1),
        ("top-3", percent(english.top3, english.words), GATE_TOP3),
        (
            "top-1 of one- and two-syllable words",
            percent(short.top1, short.words),
            GATE_SHORT_WORDS,
        ),
        (
            "top-1 of Thai-edition-only words",
            percent(thai_only.top1, thai_only.words),
            GATE_THAI_EDITION_ONLY,
        ),
    ];
    let failed: Vec<String> = gates
        .iter()
        .filter(|(_, measured, gate)| measured < gate)
        .map(|(name, measured, gate)| format!("{name}: {measured:.2}% is under {gate}%"))
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Words the user types every day, with the sounds they must get as the first reading.
const EVERYDAY_WORDS: &[(&str, &str)] = &[
    ("คน", "kʰon"),
    ("น่ารัก", "naː.rak"),
    ("ใคร", "kʰraj"),
    ("กิน", "kin"),
    ("ไข่", "kʰaj"),
    ("ไก่", "kaj"),
    ("คุณ", "kʰun"),
    ("แม่", "mɛː"),
    ("ชอบ", "t͡ɕʰɔːp"),
    ("อนาคต", "ʔa.naː.kʰot"),
    ("โรค", "roːk"),
    ("ปลาย", "plaːj"),
    ("ประสาท", "pra.saːt"),
    ("พ่อ", "pʰɔː"),
    ("ไป", "paj"),
    ("ไหน", "naj"),
    ("ไม่", "maj"),
    ("น่า", "naː"),
    ("เลย", "lɤːj"),
    ("ทักษิณ", "tʰak.sin"),
    ("มัน", "man"),
    ("ก็", "kɔː"),
    ("แน่", "nɛː"),
    ("หรอก", "rɔːk"),
    ("วันนี้", "wan.niː"),
    ("เป็น", "pen"),
    ("ไง", "ŋaj"),
    ("บ้าง", "baːŋ"),
    ("งาน", "ŋaːn"),
    ("หนัก", "nak"),
    ("ไหม", "maj"),
    ("อยาก", "jaːk"),
    ("เจอ", "t͡ɕɤː"),
    ("มา", "maː"),
    ("หา", "haː"),
    ("หน่อย", "nɔj"),
    ("ดิ", "di"),
    ("ดู", "duː"),
    ("เหมียว", "mia̯w"),
    ("ที่", "tʰiː"),
    ("ห้อง", "hɔŋ"),
    ("เรา", "raw"),
    ("ป่ะ", "pa"),
    ("อังกฤษ", "ʔaŋ.krit"),
    ("ญี่ปุ่น", "jiː.pun"),
];

#[test]
fn everyday_words_are_read_right_first() {
    let mut wrong = Vec::new();
    for &(word, sounds) in EVERYDAY_WORDS {
        let expected = parse_ipa(&format!("/{sounds}/"))
            .unwrap_or_else(|| panic!("the expected sounds of {word} do not parse: {sounds}"));
        let first = g2p(word, 1)
            .into_iter()
            .next()
            .map(|reading| reading.syls)
            .unwrap_or_default();
        if loose(&first) != loose(&expected) {
            wrong.push(format!("{word}: read {}, want {sounds}", show(&first)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
