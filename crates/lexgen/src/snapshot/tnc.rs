//! `snapshot tnc`: word counts and word-pair counts from the Thai National Corpus, as mirrored
//! by PyThaiNLP (`tnc_freq.txt`: `word<TAB>count`; `201705_2gram.txt`: `first<TAB>second<TAB>count`,
//! where `<s/>` marks a sentence boundary).
//!
//! Only counts the build can use are kept: those of candidate words (the rows of `words.tsv`
//! and `extra.tsv`, given with `--words` and `--extra`). The counts of the rest are kept only
//! as sums, so the build's totals stay right.
//!
//! Outputs:
//! - `data/sources/tnc-unigram.tsv`: `word count`, candidate words only, plus one row with an
//!   empty word: the tokens of every other pure Thai-script word, so that the rows sum to the
//!   corpus's Thai-script word tokens; and the `#candidates` row, whose count field is the
//!   fingerprint of the candidates (`crate::candidates`).
//! - `data/sources/tnc-bigram.tsv`: `prev next count`, where an empty `prev` or `next` is a
//!   sentence boundary. Kept: pairs of candidate words or boundaries, not boundary next to
//!   boundary, with a count of at least `--min-count`. One row with both fields empty holds
//!   the number of sentences: the larger of the sentence-start and sentence-end pair sums over
//!   every pure Thai-script word, before any pair is dropped.
//!
//! Both are sorted in byte order (an empty field sorts first).

use super::Candidates;
use crate::args::Flags;
use crate::tsv;
use std::collections::BTreeMap;

pub const UNIGRAM_HEADER: &str = "word\tcount";
pub const BIGRAM_HEADER: &str = "prev\tnext\tcount";

/// The TNC bigram file's sentence-boundary token.
const BOUNDARY: &str = "<s/>";

/// The pair-count threshold used for the committed snapshot; see data/SOURCES.md.
pub const MIN_PAIR_COUNT: u64 = 5;

/// What a count list gave: the rows written, the upstream lines dropped as not pure Thai
/// script, and the Thai-script words left out because they are not candidates.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    pub rows: Vec<String>,
    pub not_thai: usize,
    pub not_candidates: usize,
}

/// The unigram rows: candidate words with their summed counts, and the row with an empty word
/// that holds the rest of the Thai-script tokens.
pub fn unigrams(text: &str, candidates: &Candidates) -> Result<Taken, String> {
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    let mut taken = Taken::default();
    for (number, line) in text.lines().enumerate() {
        let Some((word, count)) = line.split_once('\t') else {
            return Err(format!("tnc unigrams: line {}: no tab", number + 1));
        };
        let count = tsv::count("tnc unigrams", count.trim())?;
        let word = word.trim();
        if tsv::is_thai_word(word) {
            *counts.entry(word).or_default() += count;
        } else {
            taken.not_thai += 1;
        }
    }
    let mut rest = 0;
    for (word, count) in counts {
        if candidates.contains(word) {
            taken.rows.push(format!("{word}\t{count}"));
        } else {
            rest += count;
            taken.not_candidates += 1;
        }
    }
    taken.rows.push(format!("\t{rest}"));
    taken.rows.push(candidates.fingerprint_row());
    Ok(taken)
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

/// The bigram rows: pairs of candidates or boundaries with a count of at least `min_count`,
/// and the row that holds the number of sentences. Returns the rows and how many upstream
/// pairs were dropped.
pub fn bigrams(
    text: &str,
    min_count: u64,
    candidates: &Candidates,
) -> Result<(Vec<String>, usize), String> {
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
    let (mut starts, mut ends) = (0u64, 0u64);
    let mut rows = Vec::new();
    for ((prev, next), count) in counts {
        if prev.is_empty() {
            starts += count;
        }
        if next.is_empty() {
            ends += count;
        }
        if count >= min_count && candidates.keeps_token(prev) && candidates.keeps_token(next) {
            rows.push(format!("{prev}\t{next}\t{count}"));
        } else {
            dropped += 1;
        }
    }
    rows.push(format!("\t\t{}", starts.max(ends)));
    Ok((rows, dropped))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(
        args,
        &[
            "--unigram",
            "--bigram",
            "--words",
            "--extra",
            "--min-count",
            "--out-unigram",
            "--out-bigram",
        ],
    )?;
    let min_count = flags.number("--min-count", MIN_PAIR_COUNT)?;
    let candidates = Candidates::from_flags(&flags)?;

    let taken = unigrams(&tsv::read(flags.required("--unigram")?)?, &candidates)?;
    let out = flags.required("--out-unigram")?;
    let kept = taken.rows.len();
    tsv::write(out, tsv::render(UNIGRAM_HEADER, taken.rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} rows; dropped {} lines that are not pure Thai script; summed {} words that are not candidates into the empty-word row",
        taken.not_thai, taken.not_candidates
    );

    let (rows, dropped) = bigrams(
        &tsv::read(flags.required("--bigram")?)?,
        min_count,
        &candidates,
    )?;
    let out = flags.required("--out-bigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(BIGRAM_HEADER, rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} rows (pairs of candidates with count >= {min_count}, and the sentence count); dropped {dropped} upstream pairs"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates(words: &[&str]) -> Candidates {
        let mut text = String::from("word\ttag\n");
        for word in words {
            text.push_str(&format!("{word}\tword\n"));
        }
        Candidates::parse(&text, "word\tipa\ttones\tformal\tcasual\tnote\n").unwrap()
    }

    #[test]
    fn unigrams_keep_candidates_and_sum_the_rest() {
        let words = candidates(&["ที่", "การ"]);
        let taken = unigrams("ที่\t10\nการ\t5\nABC\t3\nๆ\t2\nที่\t1\nเป้น\t4\n", &words).unwrap();
        let fingerprint = format!(
            "#candidates\t{}",
            crate::candidates::fingerprint(["การ", "ที่"])
        );
        assert_eq!(taken.rows, ["การ\t5", "ที่\t11", "\t4", &fingerprint]);
        assert_eq!(taken.not_thai, 2);
        assert_eq!(taken.not_candidates, 1);
        assert!(unigrams("ที่ 10\n", &words).is_err());
        assert!(unigrams("ที่\tten\n", &words).is_err());
    }

    #[test]
    fn bigrams_mark_boundaries_and_drop_rare_pairs() {
        let words = candidates(&["และ", "คน", "ไป", "กิน"]);
        let text = "<s/>\t<s/>\t50\n<s/>\tและ\t20\nคน\t<s/>\t9\nไป\tกิน\t3\nๆ\t<s/>\t40\nคน\tTV\t30\n<s/>\tเป้น\t6\n";
        let (rows, dropped) = bigrams(text, 5, &words).unwrap();
        // Sentences: starts 20 + 6, ends 9.
        assert_eq!(rows, ["\tและ\t20", "คน\t\t9", "\t\t26"]);
        assert_eq!(dropped, 5);
        assert!(bigrams("a\tb\n", 1, &words).is_err());
    }
}
