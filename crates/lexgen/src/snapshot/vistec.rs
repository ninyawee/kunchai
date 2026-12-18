//! `snapshot vistec`: word counts and word-pair counts from the hand-segmented tweets of
//! VISTEC-TP-TH-2021 (train split). Only the counts are written, never the text.
//!
//! The upstream file has one tweet per line, its tokens separated by `|`. Annotations wrap
//! tokens: `<msp value="standard">as written</msp>` marks a misspelling with its standard form,
//! `<ne>…</ne>` a named entity, `<compound>…</compound>` a compound; an annotation can open in
//! one token and close in a later one. A token that is a single space is a space in the tweet.
//!
//! How tokens are counted:
//! - Annotations are removed and the text as written is kept (`มั้ย`, not its standard `ไหม`):
//!   that is what chat users type.
//! - A trailing ๆ is removed (`สู้ๆ` counts as `สู้`); a token that is only ๆ is skipped.
//! - A token that is then a pure Thai-script word is counted. Any other token (a space,
//!   Latin, digits, punctuation, emoji) is a boundary, like the start and end of the tweet.
//!   Spaces count as boundaries because Thai writing puts a space between sentences and
//!   phrases.
//!
//! Only counts the build can use are kept: those of candidate words (the rows of `words.tsv`
//! and `extra.tsv`, given with `--words` and `--extra`). Tokens that are not candidates (most
//! of them seen once: names, elongations, key mashing) are kept only as sums.
//!
//! Outputs, sorted in byte order:
//! - `data/sources/vistec-unigram.tsv`: `word count`, candidate words only, plus one row with
//!   an empty word: the tokens of every other word, so that the rows sum to all word tokens;
//!   and the `#candidates` row, whose count field is the fingerprint of the candidates
//!   (`crate::candidates`).
//! - `data/sources/vistec-bigram.tsv`: `prev next count`, an empty `prev` or `next` being a
//!   boundary; runs of boundaries count as one; pairs below `--min-count` or with a word that is
//!   not a candidate are dropped. One row with both fields empty holds the number of
//!   sentences: the larger of the sentence-start and sentence-end pair sums, before any pair is
//!   dropped.

use super::Candidates;
use crate::args::Flags;
use crate::tsv;
use std::collections::BTreeMap;

pub const UNIGRAM_HEADER: &str = "word\tcount";
pub const BIGRAM_HEADER: &str = "prev\tnext\tcount";

/// The pair-count threshold used for the committed snapshot; see data/SOURCES.md.
pub const MIN_PAIR_COUNT: u64 = 2;

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Boundary,
    Skip,
}

/// The token with every `<…>` annotation removed.
fn strip_annotations(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        match rest[open..].find('>') {
            Some(close) => {
                out.push_str(&rest[..open]);
                rest = &rest[open + close + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn classify(raw: &str) -> Token {
    if raw.is_empty() {
        return Token::Skip;
    }
    let text = strip_annotations(raw);
    let trimmed = text.trim();
    let word = trimmed.trim_end_matches(|c: char| c == 'ๆ' || c.is_whitespace());
    if word.is_empty() && trimmed.contains('ๆ') {
        Token::Skip
    } else if tsv::is_thai_word(word) {
        Token::Word(word.to_string())
    } else {
        Token::Boundary
    }
}

/// Word and pair counts; `None` in a pair is a boundary.
#[derive(Default, Debug)]
pub struct Counts {
    pub words: BTreeMap<String, u64>,
    pub pairs: BTreeMap<(Option<String>, Option<String>), u64>,
}

impl Counts {
    /// Counts one tweet.
    pub fn add_line(&mut self, line: &str) {
        let mut prev: Option<String> = None;
        for raw in line.split('|') {
            match classify(raw) {
                Token::Skip => {}
                Token::Word(word) => {
                    *self.words.entry(word.clone()).or_default() += 1;
                    *self
                        .pairs
                        .entry((prev.take(), Some(word.clone())))
                        .or_default() += 1;
                    prev = Some(word);
                }
                Token::Boundary => {
                    if let Some(word) = prev.take() {
                        *self.pairs.entry((Some(word), None)).or_default() += 1;
                    }
                }
            }
        }
        if let Some(word) = prev {
            *self.pairs.entry((Some(word), None)).or_default() += 1;
        }
    }

    /// The rows of candidate words, then the empty-word row with every other word's tokens.
    pub fn unigram_rows(&self, candidates: &Candidates) -> Vec<String> {
        let mut rest = 0;
        let mut rows = Vec::new();
        for (word, count) in &self.words {
            if candidates.contains(word) {
                rows.push(format!("{word}\t{count}"));
            } else {
                rest += count;
            }
        }
        rows.push(format!("\t{rest}"));
        rows.push(candidates.fingerprint_row());
        rows
    }

    /// The pair rows of candidates and boundaries with a count of at least `min_count`, then
    /// the row that holds the number of sentences.
    pub fn bigram_rows(&self, min_count: u64, candidates: &Candidates) -> Vec<String> {
        let (mut starts, mut ends) = (0u64, 0u64);
        let mut rows = Vec::new();
        for ((prev, next), count) in &self.pairs {
            let prev = prev.as_deref().unwrap_or("");
            let next = next.as_deref().unwrap_or("");
            if prev.is_empty() {
                starts += count;
            }
            if next.is_empty() {
                ends += count;
            }
            if *count >= min_count && candidates.keeps_token(prev) && candidates.keeps_token(next) {
                rows.push(format!("{prev}\t{next}\t{count}"));
            }
        }
        rows.push(format!("\t\t{}", starts.max(ends)));
        rows
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(
        args,
        &[
            "--train",
            "--words",
            "--extra",
            "--min-count",
            "--out-unigram",
            "--out-bigram",
        ],
    )?;
    let min_count = flags.number("--min-count", MIN_PAIR_COUNT)?;
    let candidates = Candidates::from_flags(&flags)?;
    let mut counts = Counts::default();
    for line in tsv::read(flags.required("--train")?)?.lines() {
        counts.add_line(line);
    }
    let tokens: u64 = counts.words.values().sum();

    let rows = counts.unigram_rows(&candidates);
    let out = flags.required("--out-unigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(UNIGRAM_HEADER, rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} rows of {} words, {tokens} word tokens",
        counts.words.len()
    );

    let rows = counts.bigram_rows(min_count, &candidates);
    let out = flags.required("--out-bigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(BIGRAM_HEADER, rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} rows of {} pairs (pairs of candidates with count >= {min_count}, and the sentence count)",
        counts.pairs.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(w: &str) -> Token {
        Token::Word(w.to_string())
    }

    #[test]
    fn tokens_are_cleaned() {
        assert_eq!(classify("กิน"), word("กิน"));
        assert_eq!(classify(r#"<msp value="ไหม">มั้ย</msp>"#), word("มั้ย"));
        assert_eq!(classify("<ne>ญี่ปุ่น</ne>"), word("ญี่ปุ่น"));
        assert_eq!(classify("<compound>คุณ"), word("คุณ"));
        assert_eq!(classify("<ne>ปุ๊</ne></compound>"), word("ปุ๊"));
        assert_eq!(classify(r#"<msp value="มาก ๆ">มากๆ</msp>"#), word("มาก"));
        assert_eq!(classify("ๆ"), Token::Skip);
        assert_eq!(classify(""), Token::Skip);
        assert_eq!(classify("<ne>จับตาโลกร้อน "), word("จับตาโลกร้อน"));
        for boundary in [" ", "5555", "KFC", "#", ">", "กิน ข้าว"] {
            assert_eq!(classify(boundary), Token::Boundary, "{boundary:?}");
        }
    }

    #[test]
    fn counts_words_and_pairs_with_boundaries() {
        let mut counts = Counts::default();
        counts.add_line("ไป| |ไหน|มา|5555| | |มา|ๆ|นะ|");
        counts.add_line("มา");
        let words: Vec<_> = counts
            .words
            .iter()
            .map(|(w, c)| format!("{w}={c}"))
            .collect();
        assert_eq!(words, ["นะ=1", "มา=3", "ไป=1", "ไหน=1"]);
        let s = |w: &str| Some(w.to_string());
        let pairs: Vec<_> = counts.pairs.iter().map(|(k, c)| (k.clone(), *c)).collect();
        assert_eq!(
            pairs,
            [
                ((None, s("มา")), 2),
                ((None, s("ไป")), 1),
                ((None, s("ไหน")), 1),
                ((s("นะ"), None), 1),
                ((s("มา"), None), 2),
                ((s("มา"), s("นะ")), 1),
                ((s("ไป"), None), 1),
                ((s("ไหน"), s("มา")), 1),
            ]
        );
        let candidates = Candidates::parse(
            "word\ttag\nมา\tword\nไป\tword\n",
            "word\tipa\ttones\tformal\tcasual\tnote\nนะ\t\t\t0\t9\tparticle\n",
        )
        .unwrap();
        // Four sentences; ไหน is not a candidate.
        assert_eq!(
            counts.bigram_rows(2, &candidates),
            ["\tมา\t2", "มา\t\t2", "\t\t4"]
        );
        assert_eq!(
            counts.bigram_rows(1, &candidates),
            [
                "\tมา\t2",
                "\tไป\t1",
                "นะ\t\t1",
                "มา\t\t2",
                "มา\tนะ\t1",
                "ไป\t\t1",
                "\t\t4"
            ]
        );
        let fingerprint = format!(
            "#candidates\t{}",
            crate::candidates::fingerprint(["นะ", "มา", "ไป"])
        );
        assert_eq!(
            counts.unigram_rows(&candidates),
            ["นะ\t1", "มา\t3", "ไป\t1", "\t1", &fingerprint]
        );
    }
}
