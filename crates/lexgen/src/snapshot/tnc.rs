//! `snapshot tnc`: word counts and word-pair counts from the Thai National Corpus, as mirrored
//! by PyThaiNLP (`tnc_freq.txt`: `word<TAB>count`; `201705_2gram.txt`: `first<TAB>second<TAB>count`,
//! where `<s/>` marks a sentence boundary).
//!
//! Outputs:
//! - `data/sources/tnc-unigram.tsv`: `word count`, pure Thai-script words only.
//! - `data/sources/tnc-bigram.tsv`: `prev next count`, where an empty `prev` or `next` is a
//!   sentence boundary. Kept: pairs of Thai-script words or boundaries, not boundary next to
//!   boundary, with a count of at least `--min-count`.
//!
//! Both are sorted in byte order (an empty field sorts first).

use crate::args::Flags;
use crate::tsv;
use std::collections::BTreeMap;

pub const UNIGRAM_HEADER: &str = "word\tcount";
pub const BIGRAM_HEADER: &str = "prev\tnext\tcount";

/// The TNC bigram file's sentence-boundary token.
const BOUNDARY: &str = "<s/>";

/// The pair-count threshold used for the committed snapshot; see data/SOURCES.md.
pub const MIN_PAIR_COUNT: u64 = 12;

/// The unigram rows: Thai-script words with their summed counts. Returns the rows and how many
/// lines were dropped.
pub fn unigrams(text: &str) -> Result<(Vec<String>, usize), String> {
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    let mut dropped = 0;
    for (number, line) in text.lines().enumerate() {
        let Some((word, count)) = line.split_once('\t') else {
            return Err(format!("tnc unigrams: line {}: no tab", number + 1));
        };
        let count = tsv::count("tnc unigrams", count.trim())?;
        let word = word.trim();
        if tsv::is_thai_word(word) {
            *counts.entry(word).or_default() += count;
        } else {
            dropped += 1;
        }
    }
    let rows = counts
        .into_iter()
        .map(|(word, count)| format!("{word}\t{count}"))
        .collect();
    Ok((rows, dropped))
}

/// A bigram token as the snapshot writes it: the word, or empty for a boundary. `None` for a
/// token that is neither.
fn token(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    if raw == BOUNDARY {
        Some("")
    } else if tsv::is_thai_word(raw) {
        Some(raw)
    } else {
        None
    }
}

/// The bigram rows with a count of at least `min_count`. Returns the rows and how many upstream
/// lines were dropped.
pub fn bigrams(text: &str, min_count: u64) -> Result<(Vec<String>, usize), String> {
    let mut counts: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    let mut dropped = 0;
    for (number, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [first, second, count] = fields[..] else {
            return Err(format!(
                "tnc bigrams: line {}: expected 3 fields",
                number + 1
            ));
        };
        let count = tsv::count("tnc bigrams", count.trim())?;
        match (token(first), token(second)) {
            (Some(prev), Some(next)) if !(prev.is_empty() && next.is_empty()) => {
                *counts.entry((prev, next)).or_default() += count;
            }
            _ => dropped += 1,
        }
    }
    let mut rows = Vec::new();
    for ((prev, next), count) in counts {
        if count >= min_count {
            rows.push(format!("{prev}\t{next}\t{count}"));
        } else {
            dropped += 1;
        }
    }
    Ok((rows, dropped))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(
        args,
        &[
            "--unigram",
            "--bigram",
            "--min-count",
            "--out-unigram",
            "--out-bigram",
        ],
    )?;
    let min_count = flags.number("--min-count", MIN_PAIR_COUNT)?;

    let (rows, dropped) = unigrams(&tsv::read(flags.required("--unigram")?)?)?;
    let out = flags.required("--out-unigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(UNIGRAM_HEADER, rows).as_bytes())?;
    eprintln!("wrote {out}: {kept} rows; dropped {dropped} that are not pure Thai script");

    let (rows, dropped) = bigrams(&tsv::read(flags.required("--bigram")?)?, min_count)?;
    let out = flags.required("--out-bigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(BIGRAM_HEADER, rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} rows with count >= {min_count}; dropped {dropped} upstream pairs"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unigrams_keep_thai_words() {
        let (rows, dropped) = unigrams("ที่\t10\nการ\t5\nABC\t3\nๆ\t2\nที่\t1\n").unwrap();
        assert_eq!(rows, ["การ\t5", "ที่\t11"]);
        assert_eq!(dropped, 2);
        assert!(unigrams("ที่ 10\n").is_err());
        assert!(unigrams("ที่\tten\n").is_err());
    }

    #[test]
    fn bigrams_mark_boundaries_and_drop_rare_pairs() {
        let text =
            "<s/>\t<s/>\t50\n<s/>\tและ\t20\nคน\t<s/>\t9\nไป\tกิน\t3\nๆ\t<s/>\t40\nคน\tTV\t30\n";
        let (rows, dropped) = bigrams(text, 5).unwrap();
        assert_eq!(rows, ["\tและ\t20", "คน\t\t9"]);
        assert_eq!(dropped, 4);
        assert!(bigrams("a\tb\n", 1).is_err());
    }
}
