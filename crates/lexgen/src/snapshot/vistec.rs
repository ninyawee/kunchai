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
//! Outputs, sorted in byte order:
//! - `data/sources/vistec-unigram.tsv`: `word count`.
//! - `data/sources/vistec-bigram.tsv`: `prev next count`, an empty `prev` or `next` being a
//!   boundary; runs of boundaries count as one; pairs below `--min-count` are dropped.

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

    pub fn unigram_rows(&self) -> Vec<String> {
        self.words
            .iter()
            .map(|(word, count)| format!("{word}\t{count}"))
            .collect()
    }

    /// The pair rows with a count of at least `min_count`.
    pub fn bigram_rows(&self, min_count: u64) -> Vec<String> {
        self.pairs
            .iter()
            .filter(|(_, count)| **count >= min_count)
            .map(|((prev, next), count)| {
                format!(
                    "{}\t{}\t{count}",
                    prev.as_deref().unwrap_or(""),
                    next.as_deref().unwrap_or("")
                )
            })
            .collect()
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let flags = Flags::parse(
        args,
        &["--train", "--min-count", "--out-unigram", "--out-bigram"],
    )?;
    let min_count = flags.number("--min-count", MIN_PAIR_COUNT)?;
    let mut counts = Counts::default();
    for line in tsv::read(flags.required("--train")?)?.lines() {
        counts.add_line(line);
    }
    let tokens: u64 = counts.words.values().sum();

    let rows = counts.unigram_rows();
    let out = flags.required("--out-unigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(UNIGRAM_HEADER, rows).as_bytes())?;
    eprintln!("wrote {out}: {kept} words, {tokens} word tokens");

    let rows = counts.bigram_rows(min_count);
    let out = flags.required("--out-bigram")?;
    let kept = rows.len();
    tsv::write(out, tsv::render(BIGRAM_HEADER, rows).as_bytes())?;
    eprintln!(
        "wrote {out}: {kept} of {} pairs, those with count >= {min_count}",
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
        assert_eq!(counts.bigram_rows(2), ["\tมา\t2", "มา\t\t2"]);
        assert_eq!(counts.unigram_rows()[1], "มา\t3");
    }
}
