//! The Thai readers against the Wiktionary pronunciation snapshot in `data/sources`.
//!
//! Run with `--nocapture` to see every measured number.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use kunchai_core::phon::{Syl, Tone, show};
use kunchai_core::thai::{
    g2p, g2p_toned, parse_ipa, parse_ipa_toned, read_respelling, read_respelling_toned,
};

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

/// Rows whose readable IPA leaves a syllable without a tone, by reason. None does now; a
/// row that starts to must be listed here with its reason.
const TONELESS_IPA: &[(&str, &[RowKey])] = &[];

#[test]
fn every_readable_transcription_gives_every_tone() {
    let rows = rows();
    let excluded: HashSet<RowKey> = TONELESS_IPA
        .iter()
        .flat_map(|(_, list)| list.iter().copied())
        .collect();
    let (mut transcriptions, mut syllables) = (0, 0);
    let mut by_tone = [0usize; 5];
    let mut toneless: HashSet<(&str, &str, u32)> = HashSet::new();
    let mut surprises = Vec::new();
    for row in &rows {
        let Some(toned) = parse_ipa_toned(&row.ipa) else {
            continue;
        };
        transcriptions += 1;
        syllables += toned.len();
        for (_, tone) in &toned {
            if let Some(tone) = tone {
                by_tone[tone.id() as usize] += 1;
            }
        }
        if toned.iter().any(|(_, tone)| tone.is_none()) {
            let key = (row.word.as_str(), row.edition.as_str(), row.n);
            toneless.insert(key);
            if !excluded.contains(&key) {
                surprises.push(format!(
                    "{} {} {} {}",
                    row.word, row.edition, row.n, row.ipa
                ));
            }
        }
    }
    let counts: Vec<String> = Tone::ALL
        .iter()
        .map(|&t| format!("{} {}", t.name(), by_tone[t.id() as usize]))
        .collect();
    println!(
        "parse_ipa_toned: {transcriptions} transcriptions, {syllables} syllables ({}), \
         {} transcriptions with a toneless syllable",
        counts.join(", "),
        toneless.len()
    );
    assert!(
        surprises.is_empty(),
        "toneless and not listed: {surprises:#?}"
    );
    let stale: Vec<_> = excluded.difference(&toneless).collect();
    assert!(stale.is_empty(), "listed but toned or gone: {stale:?}");
    assert!(
        transcriptions > 47_000,
        "only {transcriptions} transcriptions"
    );
}

/// The tones of a reading, as the digits a user types: `13` for low then high.
fn digits(tones: &[Tone]) -> String {
    tones.iter().map(|t| char::from(b'0' + t.id())).collect()
}

/// Rule tone against IPA tone, counted per syllable, and whole words.
#[derive(Default)]
struct Confusion {
    /// `table[rule][ipa]`, by tone id.
    table: [[usize; 5]; 5],
    words: usize,
    words_right: usize,
}

impl Confusion {
    /// Adds one word; true when every syllable agrees.
    fn add(&mut self, rule: &[Tone], ipa: &[Tone]) -> bool {
        assert_eq!(rule.len(), ipa.len());
        for (r, i) in rule.iter().zip(ipa) {
            self.table[r.id() as usize][i.id() as usize] += 1;
        }
        let right = rule == ipa;
        self.words += 1;
        self.words_right += usize::from(right);
        right
    }

    fn words_percent(&self) -> f64 {
        percent(self.words_right, self.words)
    }

    fn syllables_percent(&self) -> f64 {
        let all: usize = self.table.iter().flatten().sum();
        percent((0..5).map(|t| self.table[t][t]).sum(), all)
    }

    /// Of the syllables the IPA gives `tone`, the share the rules give it too.
    fn recall(&self, tone: Tone) -> f64 {
        let t = tone.id() as usize;
        let whole: usize = (0..5).map(|r| self.table[r][t]).sum();
        percent(self.table[t][t], whole)
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: {} words, every tone right {} ({:.3}%); syllables right {:.3}%",
            self.words,
            self.words_right,
            self.words_percent(),
            self.syllables_percent(),
        );
        println!("  rule \\ IPA      mid     low falling    high  rising");
        for &rule in Tone::ALL {
            let row = self.table[rule.id() as usize];
            println!(
                "  {:<9} {:>7} {:>7} {:>7} {:>7} {:>7}",
                rule.name(),
                row[0],
                row[1],
                row[2],
                row[3],
                row[4]
            );
        }
        let recall: Vec<String> = Tone::ALL
            .iter()
            .map(|&t| format!("{} {:.2}%", t.name(), self.recall(t)))
            .collect();
        println!("  right, by IPA tone: {}", recall.join(", "));
    }
}

/// The syllables and tones of a transcription, when every syllable has a tone.
fn ipa_tones(ipa: &str) -> Option<(Vec<Syl>, Vec<Tone>)> {
    let toned = parse_ipa_toned(ipa)?;
    let tones = toned
        .iter()
        .map(|(_, tone)| *tone)
        .collect::<Option<Vec<_>>>()?;
    Some((toned.into_iter().map(|(syl, _)| syl).collect(), tones))
}

/// One point under what the respelling rules measure: 47,217 of 47,219 words (99.996%).
/// Both misses are data errors: ฮึย, respelt with no tone mark but transcribed high, and
/// ก็ตาม, transcribed low where ก็ is said falling (Wiktionary respells ก็ เก้าะ or ก้อ).
const GATE_RESPELLING_TONE_WORDS: f64 = 98.99;

#[test]
fn respelling_tones_agree_with_ipa() {
    let rows = rows();
    let mut score = Confusion::default();
    let mut wrong = Vec::new();
    for row in &rows {
        if row.respelling.is_empty() || row.has_tag("approximate") {
            continue;
        }
        let Some((syls, tones)) = ipa_tones(&row.ipa) else {
            continue;
        };
        let Some(toned) = read_respelling_toned(&row.respelling) else {
            continue;
        };
        let (rule_syls, rule_tones): (Vec<Syl>, Vec<Tone>) = toned.into_iter().unzip();
        if rule_syls != syls {
            continue;
        }
        if !score.add(&rule_tones, &tones) {
            wrong.push(format!(
                "{} {} {}: rule {}, IPA {}",
                row.word,
                row.respelling,
                row.ipa,
                digits(&rule_tones),
                digits(&tones)
            ));
        }
    }
    score.print("read_respelling_toned against IPA, rows whose syllables agree");
    println!("  disagreements: {wrong:#?}");
    assert!(score.words > 47_000, "only {} rows to compare", score.words);
    assert!(
        score.words_percent() >= GATE_RESPELLING_TONE_WORDS,
        "{:.3}% of words have every tone right, under {GATE_RESPELLING_TONE_WORDS}%",
        score.words_percent()
    );
}

/// One point under what the spelling rules measure on the rows where `g2p`'s first reading
/// has the IPA's syllables: words with every tone right 96.49%, syllables 98.38%, and by the
/// IPA's tone mid 99.72%, low 98.38%, falling 95.83%, high 96.12%, rising 99.99%. Most
/// misses are loan words, said with other tones than their spelling gives (วีซ่า, เมตร).
/// With vowel length ignored in the match, as the other g2p gates do, 95.66% of words.
const GATE_G2P_TONE_WORDS: f64 = 95.49;
const GATE_G2P_TONE_SYLLABLES: f64 = 97.38;
const GATE_G2P_TONE_BY_TONE: [f64; 5] = [98.72, 97.38, 94.83, 95.12, 98.99];

#[test]
fn g2p_tones_agree_with_ipa() {
    let rows = rows();
    let english_words: HashSet<&str> = rows
        .iter()
        .filter(|row| row.edition == "en")
        .map(|row| row.word.as_str())
        .collect();
    let mut score = Confusion::default();
    let mut lengthless = Confusion::default();
    let mut other_syllables = 0;
    for row in rows
        .iter()
        .filter(|row| row.n == 0 && !row.has_tag("bound"))
    {
        if row.edition != "en" && english_words.contains(row.word.as_str()) {
            continue;
        }
        let Some((syls, tones)) = ipa_tones(&row.ipa) else {
            continue;
        };
        let Some((first, rule_tones)) = g2p_toned(&row.word, 1).into_iter().next() else {
            continue;
        };
        if loose(&first.syls) == loose(&syls) {
            lengthless.add(&rule_tones, &tones);
        }
        if first.syls != syls {
            other_syllables += 1;
            continue;
        }
        score.add(&rule_tones, &tones);
    }
    score.print("g2p_toned first reading against IPA, rows whose syllables agree");
    println!("  left out: {other_syllables} rows whose first reading has other syllables");
    // Not gated: the other g2p gates ignore vowel length, and a wrong length flips falling
    // and high on an unmarked dead low-class syllable (เพชร read pʰeːt), so this is the
    // figure to set beside theirs.
    lengthless.print("the same with vowel length ignored in the match");
    assert!(score.words > 28_000, "only {} rows to compare", score.words);
    let mut failed = Vec::new();
    if score.words_percent() < GATE_G2P_TONE_WORDS {
        failed.push(format!(
            "words: {:.2}% under {GATE_G2P_TONE_WORDS}%",
            score.words_percent()
        ));
    }
    if score.syllables_percent() < GATE_G2P_TONE_SYLLABLES {
        failed.push(format!(
            "syllables: {:.2}% under {GATE_G2P_TONE_SYLLABLES}%",
            score.syllables_percent()
        ));
    }
    for &tone in Tone::ALL {
        let gate = GATE_G2P_TONE_BY_TONE[tone.id() as usize];
        if score.recall(tone) < gate {
            failed.push(format!(
                "{}: {:.2}% under {gate}%",
                tone.name(),
                score.recall(tone)
            ));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
