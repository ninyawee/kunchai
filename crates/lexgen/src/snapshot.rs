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

/// The words the build may put in the lexicon: every word of `words.tsv` and `extra.tsv`. The
/// count snapshots keep only these, since the build looks up no other word's count.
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
        let mut set = BTreeSet::new();
        for row in tsv::parse("words.tsv", words, words::HEADER)? {
            set.insert(row[0].to_string());
        }
        for row in tsv::parse("extra.tsv", extra, crate::compile::EXTRA_HEADER)? {
            set.insert(row[0].to_string());
        }
        Ok(Candidates(set))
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
