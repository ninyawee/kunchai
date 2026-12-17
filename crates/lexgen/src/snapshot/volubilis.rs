//! `snapshot volubilis`: Thai respellings from the Volubilis Database (an `.xlsx` workbook).
//!
//! The first sheet has a title row, then a header row naming the columns (`THA (Thai)`,
//! `SYLLAB`, …, each followed by a line naming a font), then one row per entry. `SYLLAB` holds
//! the entry's syllables in the same Thai respelling notation Wiktionary uses, in brackets:
//! `[อะ-นา-คด]`; a space separates the words of a phrase, `...` or `…` marks a respelling
//! that stops early, and ` = ` separates alternative readings.
//!
//! Output, `data/sources/volubilis.tsv`: `word respelling`, sorted. Kept: entries whose Thai
//! is one pure Thai-script word, with a complete respelling. Cleaning: no-break spaces and
//! stray whitespace are trimmed; the brackets are removed; spaces inside a respelling become
//! `-`. An entry listing alternative spellings (`;` or ` = `) is split, and each spelling is
//! paired with the respelling in the same place when the counts agree, or given every
//! respelling when the entry has one spelling; any other entry with alternatives is dropped.

use crate::args::Flags;
use crate::tsv;
use calamine::{Data, Reader, Xlsx, open_workbook};

pub const HEADER: &str = "word\trespelling";

/// What the workbook gave: rows kept, and entries passed over for each reason.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    pub rows: Vec<String>,
    pub no_respelling: usize,
    pub not_one_word: usize,
    pub unpaired: usize,
}

/// Splits on `;` and ` = ` and trims each part (no-break spaces included).
fn alternatives(text: &str) -> Vec<String> {
    text.split(';')
        .flat_map(|part| part.split(" = "))
        .map(clean)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Trims whitespace, no-break spaces included, and turns inner whitespace runs into one space.
fn clean(text: &str) -> String {
    text.split(|c: char| c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A cleaned respelling, or `None` if it is incomplete or holds anything but Thai script and
/// separators.
fn respelling(text: &str) -> Option<String> {
    let text = text.trim_start_matches('[').trim_end_matches(']');
    let joined = clean(text).replace(' ', "-");
    let ok = !joined.is_empty()
        && !joined.starts_with('-')
        && !joined.ends_with('-')
        && !joined.contains("--")
        && joined.split('-').all(tsv::is_thai_word);
    ok.then_some(joined)
}

/// Takes one entry: its Thai cell and its SYLLAB cell.
pub fn take(thai: &str, syllab: &str, into: &mut Taken) {
    let syllab = clean(syllab);
    if syllab.is_empty() || syllab.contains("...") || syllab.contains('…') {
        into.no_respelling += 1;
        return;
    }
    let words = alternatives(thai);
    if words.is_empty() || !words.iter().all(|w| tsv::is_thai_word(w)) {
        into.not_one_word += 1;
        return;
    }
    let inner = syllab.trim_start_matches('[').trim_end_matches(']');
    let readings: Option<Vec<String>> = inner.split(" = ").map(respelling).collect();
    let Some(readings) = readings else {
        into.no_respelling += 1;
        return;
    };
    if words.len() == 1 {
        for reading in &readings {
            into.rows.push(format!("{}\t{reading}", words[0]));
        }
    } else if words.len() == readings.len() {
        for (word, reading) in words.iter().zip(&readings) {
            into.rows.push(format!("{word}\t{reading}"));
        }
    } else {
        into.unpaired += 1;
    }
}

fn cell_text(cell: Option<&Data>) -> String {
    match cell {
        Some(Data::String(s)) => s.clone(),
        Some(Data::Empty) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// The column whose header cell starts with `name` (the header also names a font after a
/// line break).
fn column(header: &[Data], name: &str) -> Option<usize> {
    header
        .iter()
        .position(|cell| cell_text(Some(cell)).trim_start().starts_with(name))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(args, &["--xlsx", "--out"])?;
    let path = flags.required("--xlsx")?;
    let mut workbook: Xlsx<_> =
        open_workbook(path).map_err(|e| format!("cannot open {path}: {e}"))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| format!("{path}: no worksheet"))?
        .map_err(|e| format!("{path}: {e}"))?;
    let rows: Vec<&[Data]> = range.rows().collect();
    let header_at = rows
        .iter()
        .take(10)
        .position(|row| column(row, "SYLLAB").is_some())
        .ok_or_else(|| format!("{path}: no header row with a SYLLAB column"))?;
    let header = rows[header_at];
    let thai = column(header, "THA ").ok_or_else(|| format!("{path}: no `THA` column"))?;
    let syllab = column(header, "SYLLAB").ok_or_else(|| format!("{path}: no SYLLAB column"))?;
    let mut taken = Taken::default();
    for row in &rows[header_at + 1..] {
        take(
            &cell_text(row.get(thai)),
            &cell_text(row.get(syllab)),
            &mut taken,
        );
    }
    let text = tsv::render(HEADER, taken.rows);
    let out = flags.required("--out")?;
    tsv::write(out, text.as_bytes())?;
    eprintln!(
        "wrote {out}: {} rows from {} entries; passed over {} without a complete respelling, {} not one Thai word, {} with alternatives that do not pair",
        text.lines().count() - 1,
        rows.len() - header_at - 1,
        taken.no_respelling,
        taken.not_one_word,
        taken.unpaired
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken(entries: &[(&str, &str)]) -> Taken {
        let mut taken = Taken::default();
        for (thai, syllab) in entries {
            take(thai, syllab, &mut taken);
        }
        taken
    }

    #[test]
    fn keeps_single_words_with_complete_respellings() {
        let got = taken(&[
            ("อนาคต", "[อะ-นา-คด]"),
            ("แอ่นอก\u{a0}", "[แอ่น อก]"),
            ("เอาแต่ใจตนเอง", "[เอา ...]"),
            ("แบบผสม", "[แบบ …]"),
            ("อัคร-", "[อัก-คฺระ-]"),
            ("แบ่งออกเป็น 2 ฝ่าย", "[แบ่ง ออก เป็น สอง ฝ่าย]"),
            ("อาหารมื้อเช้า ", "[อา-หาน มื้อ เช้า]"),
            ("อาบัน", ""),
        ]);
        assert_eq!(
            taken_rows(&got),
            [
                "อนาคต\tอะ-นา-คด",
                "แอ่นอก\tแอ่น-อก",
                "อาหารมื้อเช้า\tอา-หาน-มื้อ-เช้า"
            ]
        );
        assert_eq!(got.no_respelling, 3);
        assert_eq!(got.not_one_word, 2);
    }

    fn taken_rows(taken: &Taken) -> Vec<&str> {
        taken.rows.iter().map(String::as_str).collect()
    }

    #[test]
    fn alternatives_pair_up() {
        let got = taken(&[
            ("แอกทิเนียม = แอ๊กทิเนี่ยม", "[แอ๊ก-ทิ-เนียม = แอ๊ก-ทิ-เนี่ยม]"),
            ("แอลกอฮอล์", "[แอน-กอ-ฮอ = แอล-กอ-ฮอ]"),
            ("กาย\u{a0}; กายา", "[กาย]"),
            ("อ้า\u{a0}; อ้าาา", "[อ้า = อ้า = อ้า]"),
        ]);
        assert_eq!(
            taken_rows(&got),
            [
                "แอกทิเนียม\tแอ๊ก-ทิ-เนียม",
                "แอ๊กทิเนี่ยม\tแอ๊ก-ทิ-เนี่ยม",
                "แอลกอฮอล์\tแอน-กอ-ฮอ",
                "แอลกอฮอล์\tแอล-กอ-ฮอ"
            ]
        );
        assert_eq!(got.unpaired, 2);
    }
}
