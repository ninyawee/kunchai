//! `snapshot words`: the strings that may become lexicon words.
//!
//! Inputs: PyThaiNLP's `words_th.txt` and `countries_th.txt` (one name per line), and
//! thai-province-data's `provinces.json` (an array of objects with `name.th`).
//!
//! Output, `data/sources/words.tsv`: `word tag`, sorted. `tag` says which list the row is
//! from: `word` (words_th), `country` or `province`. A string on several lists has one row
//! per list. Only pure Thai-script strings are kept (`tsv::is_thai_word`): entries with spaces,
//! digits, dots, Latin letters, ๆ or ฯ are dropped.
//!
//! One more tag marks a hazard: `abbreviation` is added to a `word` row when words_th also
//! lists the same letters with dots (`กค` beside `ก.ค.`). Such a string is often only the
//! abbreviation with its dots lost, which nobody says as a word; the build keeps it only if a
//! dictionary reads it.

use crate::args::Flags;
use crate::tsv;
use serde_json::Value;

pub const HEADER: &str = "word\ttag";

/// What a list gave: the rows kept and how many lines were dropped as not pure Thai script.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    pub rows: Vec<String>,
    pub dropped: usize,
}

/// Takes one name per line, tagging each kept line with `tag`. Blank lines are skipped.
pub fn from_lines(text: &str, tag: &str, into: &mut Taken) {
    for line in text.lines() {
        let word = line.trim();
        if word.is_empty() {
            continue;
        }
        if tsv::is_thai_word(word) {
            into.rows.push(format!("{word}\t{tag}"));
        } else {
            into.dropped += 1;
        }
    }
}

/// Takes the Thai name of every province in thai-province-data's `provinces.json`.
pub fn from_provinces(json: &str, into: &mut Taken) -> Result<(), String> {
    let all: Value = serde_json::from_str(json).map_err(|e| format!("provinces: {e}"))?;
    let list = all
        .as_array()
        .ok_or("provinces: expected a JSON array of provinces")?;
    for province in list {
        let name = province
            .pointer("/name/th")
            .and_then(Value::as_str)
            .ok_or("provinces: a province has no `name.th`")?
            .trim();
        if tsv::is_thai_word(name) {
            into.rows.push(format!("{name}\tprovince"));
        } else {
            into.dropped += 1;
        }
    }
    Ok(())
}

/// The `abbreviation` rows: each string of `text` (one per line) that is a pure Thai-script
/// word once its dots and spaces are removed, had dots, and is itself a line of `text`.
pub fn abbreviations(text: &str, into: &mut Taken) {
    let lines: std::collections::BTreeSet<&str> = text.lines().map(str::trim).collect();
    let mut found = std::collections::BTreeSet::new();
    for line in &lines {
        if !line.contains('.') {
            continue;
        }
        let bare: String = line.chars().filter(|c| *c != '.' && *c != ' ').collect();
        if tsv::is_thai_word(&bare) && lines.contains(bare.as_str()) {
            found.insert(bare);
        }
    }
    for word in found {
        into.rows.push(format!("{word}\tabbreviation"));
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(args, &["--words", "--countries", "--provinces", "--out"])?;
    let mut taken = Taken::default();
    let words = tsv::read(flags.required("--words")?)?;
    from_lines(&words, "word", &mut taken);
    abbreviations(&words, &mut taken);
    from_lines(
        &tsv::read(flags.required("--countries")?)?,
        "country",
        &mut taken,
    );
    from_provinces(&tsv::read(flags.required("--provinces")?)?, &mut taken)?;
    let text = tsv::render(HEADER, taken.rows);
    let out = flags.required("--out")?;
    tsv::write(out, text.as_bytes())?;
    eprintln!(
        "wrote {out}: {} rows; dropped {} entries that are not pure Thai script",
        text.lines().count() - 1,
        taken.dropped
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_tags() {
        let mut taken = Taken::default();
        from_lines(
            "คน\nต่างๆ\nพ.ศ.\nok\n\n ไก่ \nกรม ทหาร\nฯลฯ\nปี 2\n",
            "word",
            &mut taken,
        );
        from_lines("ญี่ปุ่น\n", "country", &mut taken);
        assert_eq!(taken.rows, ["คน\tword", "ไก่\tword", "ญี่ปุ่น\tcountry"]);
        assert_eq!(taken.dropped, 6);
    }

    #[test]
    fn undotted_twins_of_abbreviations_are_marked() {
        let mut taken = Taken::default();
        abbreviations("กค\nก.ค.\nรอ\nร.อ.\nพ.ศ.\nส.ส.ส.\nสสส\nคน\n", &mut taken);
        // พศ is not on the list, so it gets no row.
        assert_eq!(
            taken.rows,
            ["กค\tabbreviation", "รอ\tabbreviation", "สสส\tabbreviation"]
        );
    }

    #[test]
    fn provinces_from_json() {
        let json = r#"[{"id":1,"name":{"th":"กรุงเทพมหานคร","en":"Bangkok"}},
                       {"id":2,"name":{"th":"น่าน","en":"Nan"}}]"#;
        let mut taken = Taken::default();
        from_provinces(json, &mut taken).unwrap();
        assert_eq!(taken.rows, ["กรุงเทพมหานคร\tprovince", "น่าน\tprovince"]);
        assert!(from_provinces(r#"[{"id":1}]"#, &mut Taken::default()).is_err());
        assert!(from_provinces("{}", &mut Taken::default()).is_err());
    }
}
