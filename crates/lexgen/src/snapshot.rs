//! `snapshot <source>`: reads upstream files from `data/raw/` and writes TSVs under
//! `data/sources/`. Each source is its own module.

mod tnc;
mod vistec;
mod volubilis;
mod wiktionary;
mod words;

use crate::args::Flags;
use crate::tsv;
use std::collections::BTreeSet;

/// The words the build may put in the lexicon (`crate::candidates`). The count snapshots keep
/// only these, since the build looks up no other word's count.
pub struct Candidates(BTreeSet<String>);

impl Candidates {
    /// Reads the files named by `--words` and `--extra`.
    pub fn from_flags(flags: &Flags) -> Result<Candidates, String> {
        Candidates::parse(
            &tsv::read(flags.required("--words")?)?,
            &tsv::read(flags.required("--extra")?)?,
        )
    }

    /// The first field of every row of `words.tsv` and `extra.tsv`, given as text.
    pub fn parse(words: &str, extra: &str) -> Result<Candidates, String> {
        let words = tsv::parse("words.tsv", words, words::HEADER)?;
        let extra = tsv::parse("extra.tsv", extra, crate::compile::EXTRA_HEADER)?;
        let set = crate::candidates::candidates(
            words.iter().map(|row| row[0]),
            extra.iter().map(|row| row[0]),
        );
        Ok(Candidates(set.into_iter().map(str::to_string).collect()))
    }

    /// The unigram row that records which candidates a count snapshot was made for.
    pub fn fingerprint_row(&self) -> String {
        format!(
            "{}\t{}",
            crate::candidates::FINGERPRINT_ROW,
            crate::candidates::fingerprint(self.0.iter().map(String::as_str))
        )
    }

    pub fn contains(&self, word: &str) -> bool {
        self.0.contains(word)
    }

    /// True for a pair token that the build can use: a boundary (empty) or a candidate.
    pub fn keeps_token(&self, token: &str) -> bool {
        token.is_empty() || self.contains(token)
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let Some((source, rest)) = args.split_first() else {
        return Err(format!("`snapshot` needs a source\n{}", crate::usage()));
    };
    match source.as_str() {
        "wiktionary" => wiktionary::run(rest),
        "words" => words::run(rest),
        "tnc" => tnc::run(rest),
        "vistec" => vistec::run(rest),
        "volubilis" => volubilis::run(rest),
        other => Err(format!(
            "unknown snapshot source `{other}`\n{}",
            crate::usage()
        )),
    }
}
