//! `snapshot wiktionary`: the pronunciations of Thai words in English and Thai Wiktionary, read
//! from kaikki.org's wiktextract JSONL dumps (one JSON object per line, one line per part of
//! speech or etymology of a headword).
//!
//! Output, `data/sources/wiktionary.tsv`: `word edition n respelling ipa tags`, sorted by word,
//! then edition, then n, in byte order.
//!
//! How the dumps lay out a pronunciation. Both editions expand the same `th-pron` template into
//! an entry's `sounds` array: first every Thai respelling, in order, then every IPA string, in
//! the same order, so the k-th respelling goes with the k-th IPA. Nothing else ties them.
//! - English edition: a respelling is a sound with `other` whose `raw_tags` hold `Phonemic` (or
//!   `Orthographic/Phonemic` when it equals the spelling). A bound form carries the raw tag
//!   `bound form` (once, `when in combination`).
//! - Thai edition: a respelling is a sound with `other` whose `tags` hold `phoneme`; a bound
//!   form also has `compound`. Entries without `th-pron` sometimes give a hand-written respelling
//!   tagged `เทียบเสียงภาษาไทยโดยประมาณ` ("approximate"), often with a phonetic `[...]` IPA;
//!   these come after the `th-pron` respellings and take the IPA strings left over.
//!
//! IPA strings with `tags`, a `note`, or raw tags other than `ตามทฤษฎี` belong to other languages or dialects (Chinese readings
//! in an etymology, Northern Thai) and are skipped.

use crate::args::Flags;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};

pub const HEADER: &str = "word\tedition\tn\trespelling\tipa\ttags";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Edition {
    En,
    Th,
}

impl Edition {
    pub fn code(self) -> &'static str {
        match self {
            Edition::En => "en",
            Edition::Th => "th",
        }
    }
}

/// One pronunciation of a word. Either field may be empty, not both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pron {
    pub respelling: String,
    pub ipa: String,
    pub tags: Vec<String>,
}

/// The distinct pronunciations of each word in one edition, in the order the dump first gives
/// them.
pub struct Collector {
    edition: Edition,
    words: BTreeMap<String, Vec<Pron>>,
}

impl Collector {
    pub fn new(edition: Edition) -> Collector {
        Collector {
            edition,
            words: BTreeMap::new(),
        }
    }

    /// Takes one line of the dump. Entries for other languages, headwords that are not pure
    /// Thai script, and entries without a pronunciation are passed over.
    pub fn add_line(&mut self, line: &str) -> Result<(), String> {
        if line.trim().is_empty() {
            return Ok(());
        }
        let entry: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if entry.get("lang_code").and_then(Value::as_str) != Some("th") {
            return Ok(());
        }
        let Some(word) = entry.get("word").and_then(Value::as_str) else {
            return Ok(());
        };
        if !is_thai_word(word) {
            return Ok(());
        }
        let Some(sounds) = entry.get("sounds").and_then(Value::as_array) else {
            return Ok(());
        };
        let found = entry_prons(self.edition, sounds);
        if found.is_empty() {
            return Ok(());
        }
        let known = self.words.entry(word.to_string()).or_default();
        for pron in found {
            match known
                .iter_mut()
                .find(|k| k.respelling == pron.respelling && k.ipa == pron.ipa)
            {
                Some(same) => add_tags(&mut same.tags, &pron.tags),
                None => known.push(pron),
            }
        }
        Ok(())
    }

    /// Each word's pronunciations, numbered. A pronunciation that has only a respelling, or
    /// only an IPA, is dropped when another pronunciation of the word has the same string
    /// paired: it is the same reading given twice.
    pub fn into_rows(self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (word, prons) in self.words {
            let kept = prons.iter().filter(|p| {
                let echoed_respelling = p.ipa.is_empty()
                    && prons
                        .iter()
                        .any(|q| !q.ipa.is_empty() && q.respelling == p.respelling);
                let echoed_ipa = p.respelling.is_empty()
                    && prons
                        .iter()
                        .any(|q| !q.respelling.is_empty() && q.ipa == p.ipa);
                !echoed_respelling && !echoed_ipa
            });
            for (n, pron) in kept.enumerate() {
                rows.push(Row {
                    word: word.clone(),
                    edition: self.edition,
                    n,
                    pron: pron.clone(),
                });
            }
        }
        rows
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub word: String,
    pub edition: Edition,
    pub n: usize,
    pub pron: Pron,
}

impl Row {
    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.word,
            self.edition.code(),
            self.n,
            self.pron.respelling,
            self.pron.ipa,
            self.pron.tags.join(",")
        )
    }
}

/// True when `word` is made only of Thai letters, vowels, tone marks and signs:
/// U+0E01–U+0E3A and U+0E40–U+0E4E, without ฯ (U+0E2F) or ๆ (U+0E46).
pub fn is_thai_word(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|c| {
            matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E40}'..='\u{0E4E}') && c != 'ฯ' && c != 'ๆ'
        })
}

/// The pronunciations one entry gives, pairing respellings with IPA strings by position.
fn entry_prons(edition: Edition, sounds: &[Value]) -> Vec<Pron> {
    let mut main = Vec::new();
    let mut approximate = Vec::new();
    let mut ipas = Vec::new();
    for sound in sounds {
        let tags = strings(sound.get("tags"));
        let raw_tags = strings(sound.get("raw_tags"));
        if let Some(ipa) = sound.get("ipa").and_then(Value::as_str) {
            let foreign = !tags.is_empty()
                || sound.get("note").is_some()
                || raw_tags.iter().any(|t| t != THEORETICAL_TH);
            if !foreign {
                // An empty `//` still holds its place, so later IPA strings keep their pairing.
                let mut ipa = clean(ipa);
                if ipa.trim_matches(['/', '[', ']', ' ']).is_empty() {
                    ipa.clear();
                }
                ipas.push((ipa, our_tags(edition, &tags, &raw_tags)));
            }
            continue;
        }
        let Some(other) = sound.get("other").and_then(Value::as_str) else {
            continue;
        };
        let respelling = (clean(other), our_tags(edition, &tags, &raw_tags));
        match edition {
            Edition::En => {
                if raw_tags
                    .iter()
                    .any(|t| t == "Phonemic" || t == "Orthographic/Phonemic")
                {
                    main.push(respelling);
                }
            }
            Edition::Th => {
                if tags.iter().any(|t| t == "phoneme") {
                    main.push(respelling);
                } else if raw_tags.iter().any(|t| t == APPROXIMATE_TH) {
                    approximate.push(respelling);
                }
            }
        }
    }
    let respellings: Vec<_> = main.into_iter().chain(approximate).collect();
    let count = respellings.len().max(ipas.len());
    let mut prons = Vec::new();
    for k in 0..count {
        let (respelling, mut tags) = respellings.get(k).cloned().unwrap_or_default();
        let (ipa, ipa_tags) = ipas.get(k).cloned().unwrap_or_default();
        add_tags(&mut tags, &ipa_tags);
        if respelling.is_empty() && ipa.is_empty() {
            continue;
        }
        let pron = Pron {
            respelling,
            ipa,
            tags,
        };
        match prons
            .iter_mut()
            .find(|p: &&mut Pron| p.respelling == pron.respelling && p.ipa == pron.ipa)
        {
            Some(same) => add_tags(&mut same.tags, &pron.tags),
            None => prons.push(pron),
        }
    }
    prons
}

/// The Thai edition's raw tag for an IPA string given as the theoretical reading; the only raw
/// tag a Thai IPA string carries. Chinese readings carry dialect names there instead.
const THEORETICAL_TH: &str = "ตามทฤษฎี";

/// The Thai edition's raw tag for a hand-written, approximate respelling.
const APPROXIMATE_TH: &str = "เทียบเสียงภาษาไทยโดยประมาณ";

/// What an upstream tag becomes in the snapshot, or `None` for tags that only say what kind of
/// line it is (respelling, spelling, which etymology) and so carry nothing once the line is
/// read. Thai-language tags are put into English so both editions use one vocabulary; any other
/// tag is kept, lowercased.
fn map_tag(edition: Edition, tag: &str) -> Option<String> {
    let mapped = match (edition, tag) {
        (Edition::En, "Phonemic" | "Orthographic" | "Orthographic/Phonemic") => return None,
        (Edition::En, "Unorthographical" | "Short" | "-ɔɔ r-") => return None,
        (Edition::En, t) if t.contains("for ety") => return None,
        (Edition::En, "bound form" | "when in combination") => "bound",
        (Edition::Th, "phoneme" | "unorthographical" | "short") => return None,
        (Edition::Th, t) if t.starts_with("สำหรับรากศัพท์") => {
            return None;
        }
        (Edition::Th, "compound") => "bound",
        (Edition::Th, APPROXIMATE_TH) => "approximate",
        (Edition::Th, "เสียงพยัญชนะซ้ำ") => "reduplication",
        (Edition::Th, THEORETICAL_TH) => "theoretical",
        (Edition::Th, "พบในร้อยกรอง") => "poetic",
        (Edition::Th, "คำนาม") => "noun",
        (Edition::Th, "คำกริยา") => "verb",
        (_, "ล้าสมัย" | "ล้าสม้ย") => "obsolete",
        (_, t) => return Some(t.to_lowercase()),
    };
    Some(mapped.to_string())
}

fn our_tags(edition: Edition, tags: &[String], raw_tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for tag in tags.iter().chain(raw_tags) {
        if let Some(mapped) = map_tag(edition, tag) {
            let mapped: String = mapped
                .chars()
                .filter(|c| *c != ',' && !c.is_control())
                .collect();
            let mapped = mapped.trim().to_string();
            if !mapped.is_empty() {
                add_tags(&mut out, &[mapped]);
            }
        }
    }
    out
}

fn add_tags(into: &mut Vec<String>, more: &[String]) {
    for tag in more {
        if !into.contains(tag) {
            into.push(tag.clone());
        }
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The upstream string with surrounding space trimmed and tabs or line breaks made spaces, so
/// it fits in one TSV field.
fn clean(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn read_dump(path: &str, edition: Edition) -> Result<Vec<Row>, String> {
    let file = File::open(path).map_err(|e| format!("cannot open {path}: {e}"))?;
    let mut collector = Collector::new(edition);
    for (number, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("{path}: line {}: {e}", number + 1))?;
        collector
            .add_line(&line)
            .map_err(|e| format!("{path}: line {}: {e}", number + 1))?;
    }
    Ok(collector.into_rows())
}

/// The snapshot as text: the header, then one line per row, each ending in LF.
pub fn render(mut rows: Vec<Row>) -> String {
    rows.sort_by(|a, b| (&a.word, a.edition, a.n).cmp(&(&b.word, b.edition, b.n)));
    let mut out = String::from(HEADER);
    out.push('\n');
    for row in &rows {
        out.push_str(&row.line());
        out.push('\n');
    }
    out
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(args, &["--en", "--th", "--out"])?;
    let en = read_dump(flags.required("--en")?, Edition::En)?;
    let th = read_dump(flags.required("--th")?, Edition::Th)?;
    let (en_rows, th_rows) = (en.len(), th.len());
    let text = render(en.into_iter().chain(th).collect());
    let out = flags.required("--out")?;
    File::create(out)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("cannot write {out}: {e}"))?;
    eprintln!("wrote {out}: {en_rows} rows from en, {th_rows} rows from th");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(edition: Edition, lines: &[&str]) -> Vec<String> {
        let mut collector = Collector::new(edition);
        for line in lines {
            collector.add_line(line).unwrap();
        }
        collector.into_rows().iter().map(Row::line).collect()
    }

    const ROMAN: &str = r#"{"tags":["romanization"],"raw_tags":["Paiboon"],"roman":"x"}"#;

    #[test]
    fn plain_entry() {
        let line = format!(
            r#"{{"word":"โรค","lang_code":"th","pos":"noun","sounds":[
                {{"raw_tags":["Orthographic"],"other":"โรค"}},
                {{"raw_tags":["Phonemic"],"other":"โรก"}},
                {ROMAN},
                {{"ipa":"/roːk̚˥˩/"}}]}}"#
        )
        .replace('\n', "");
        assert_eq!(rows(Edition::En, &[&line]), ["โรค\ten\t0\tโรก\t/roːk̚˥˩/\t"]);
    }

    #[test]
    fn two_pronunciations_pair_in_order() {
        let line = r#"{"word":"ไหม","lang_code":"th","sounds":[{"raw_tags":["Orthographic"],"other":"ไหม"},{"raw_tags":["Phonemic"],"other":"ไหฺม"},{"tags":["colloquial"],"raw_tags":["Phonemic"],"other":"ไม้"},{"ipa":"/maj˩˩˦/"},{"ipa":"/maj˦˥/"}]}"#;
        assert_eq!(
            rows(Edition::En, &[line]),
            [
                "ไหม\ten\t0\tไหฺม\t/maj˩˩˦/\t",
                "ไหม\ten\t1\tไม้\t/maj˦˥/\tcolloquial"
            ]
        );
    }

    #[test]
    fn bound_form_is_tagged() {
        let line = r#"{"word":"อนาคต","lang_code":"th","sounds":[{"raw_tags":["Phonemic"],"other":"อะ-นา-คด"},{"raw_tags":["bound form","Phonemic"],"other":"อะ-นา-คด-ตะ-"},{"ipa":"/ʔa˨˩.naː˧.kʰot̚˦˥/"},{"ipa":"/ʔa˨˩.naː˧.kʰot̚˦˥.ta˨˩./"}]}"#;
        assert_eq!(
            rows(Edition::En, &[line]),
            [
                "อนาคต\ten\t0\tอะ-นา-คด\t/ʔa˨˩.naː˧.kʰot̚˦˥/\t",
                "อนาคต\ten\t1\tอะ-นา-คด-ตะ-\t/ʔa˨˩.naː˧.kʰot̚˦˥.ta˨˩./\tbound"
            ]
        );
    }

    #[test]
    fn parts_of_speech_repeating_a_reading_give_it_once() {
        let noun = r#"{"word":"เขา","lang_code":"th","pos":"noun","sounds":[{"raw_tags":["Orthographic/Phonemic"],"other":"เขา"},{"ipa":"/kʰaw˩˩˦/"}]}"#;
        let pron = r#"{"word":"เขา","lang_code":"th","pos":"pron","sounds":[{"raw_tags":["Phonemic"],"other":"เขา"},{"tags":["informal"],"raw_tags":["Phonemic"],"other":"เค้า"},{"ipa":"/kʰaw˩˩˦/"},{"ipa":"/kʰaw˦˥/"}]}"#;
        assert_eq!(
            rows(Edition::En, &[noun, pron]),
            [
                "เขา\ten\t0\tเขา\t/kʰaw˩˩˦/\t",
                "เขา\ten\t1\tเค้า\t/kʰaw˦˥/\tinformal"
            ]
        );
    }

    #[test]
    fn headwords_outside_thai_script_are_dropped() {
        let lines = [
            r#"{"word":"ทีวี 3","lang_code":"th","sounds":[{"ipa":"/tʰiː˧.wiː˧/"}]}"#,
            r#"{"word":"ต่างๆ","lang_code":"th","sounds":[{"ipa":"/taːŋ˨˩/"}]}"#,
            r#"{"word":"ᩈᩮᩬᩥ᩶ᩋ","lang_code":"th","sounds":[{"note":"Chiang Mai","ipa":"/sɯa̯˥˥˨/"}]}"#,
            r#"{"word":"ok","lang_code":"th","sounds":[{"ipa":"/ʔoː˧.keː˧/"}]}"#,
        ];
        assert!(rows(Edition::En, &lines).is_empty());
        assert!(is_thai_word("น้ำ"));
        assert!(!is_thai_word("ฯลฯ"));
    }

    #[test]
    fn thai_edition_entry() {
        let line = r#"{"word":"คุณ","lang_code":"th","lang":"ไทย","sounds":[{"tags":["phoneme"],"other":"คุน"},{"tags":["compound","phoneme"],"other":"คุน-นะ-"},{"roman":"khun","tags":["romanization","Paiboon"]},{"ipa":"/kʰun˧/"},{"ipa":"/kʰun˧.na˦˥./"},{"ipa":"/kʰun/","tags":["Min-Nan","Sinological-IPA"]}]}"#;
        assert_eq!(
            rows(Edition::Th, &[line]),
            [
                "คุณ\tth\t0\tคุน\t/kʰun˧/\t",
                "คุณ\tth\t1\tคุน-นะ-\t/kʰun˧.na˦˥./\tbound"
            ]
        );
    }

    #[test]
    fn thai_edition_hand_written_and_empty_readings() {
        let with_th_pron = r#"{"word":"โคลอน","lang_code":"th","sounds":[{"tags":["phoneme"],"other":"โค-ลอน"},{"ipa":"/kʰoː˧.lɔːn˧/"},{"raw_tags":["เทียบเสียงภาษาไทยโดยประมาณ"],"other":"โค-ลอน"}]}"#;
        let without = r#"{"word":"ฮ้อ","lang_code":"th","sounds":[{"ipa":"[hɔː˦˥]"},{"raw_tags":["เทียบเสียงภาษาไทยโดยประมาณ"],"other":"ฮ้อ"}]}"#;
        let empty_ipa = r#"{"word":"ฟอ","lang_code":"th","sounds":[{"tags":["phoneme"],"other":"ฟอ"},{"tags":["phoneme"],"other":"ฟอ-ฟอ"},{"ipa":"//"},{"ipa":"/fɔː˧.fɔː˧/"}]}"#;
        assert_eq!(
            rows(Edition::Th, &[with_th_pron, without, empty_ipa]),
            [
                "ฟอ\tth\t0\tฟอ\t\t",
                "ฟอ\tth\t1\tฟอ-ฟอ\t/fɔː˧.fɔː˧/\t",
                "ฮ้อ\tth\t0\tฮ้อ\t[hɔː˦˥]\tapproximate",
                "โคลอน\tth\t0\tโค-ลอน\t/kʰoː˧.lɔːn˧/\t"
            ]
        );
    }

    #[test]
    fn render_sorts_and_writes_the_header() {
        let row = |word: &str, edition, n| Row {
            word: word.to_string(),
            edition,
            n,
            pron: Pron {
                respelling: String::new(),
                ipa: "/a/".to_string(),
                tags: vec![],
            },
        };
        let text = render(vec![
            row("ข", Edition::En, 0),
            row("ก", Edition::Th, 0),
            row("ก", Edition::En, 1),
            row("ก", Edition::En, 0),
        ]);
        assert_eq!(
            text,
            format!(
                "{HEADER}\nก\ten\t0\t\t/a/\t\nก\ten\t1\t\t/a/\t\nก\tth\t0\t\t/a/\t\nข\ten\t0\t\t/a/\t\n"
            )
        );
    }
}
