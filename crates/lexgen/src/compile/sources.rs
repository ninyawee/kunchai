//! Reads the snapshots in `data/sources/` into a `pipeline::Sources`.

use super::pipeline::{Counts, ExtraRow, Sources, WiktionaryRow};
use crate::tsv;
use kunchai_core::phon::Tone;

pub const EXTRA_HEADER: &str = "word\tipa\ttones\tformal\tcasual\tnote";
const WORDS_HEADER: &str = "word\ttag";
const WIKTIONARY_HEADER: &str = "word\tedition\tn\trespelling\tipa\ttags";
const VOLUBILIS_HEADER: &str = "word\trespelling";
const UNIGRAM_HEADER: &str = "word\tcount";
const BIGRAM_HEADER: &str = "prev\tnext\tcount";

/// The text of every snapshot the build reads, by file name.
pub struct Texts {
    pub words: String,
    pub extra: String,
    pub wiktionary: String,
    pub volubilis: String,
    pub tnc_unigram: String,
    pub tnc_bigram: String,
    pub vistec_unigram: String,
    pub vistec_bigram: String,
}

impl Texts {
    /// Reads every snapshot from `dir`.
    pub fn read(dir: &str) -> Result<Texts, String> {
        let file = |name: &str| tsv::read(&format!("{dir}/{name}"));
        Ok(Texts {
            words: file("words.tsv")?,
            extra: file("extra.tsv")?,
            wiktionary: file("wiktionary.tsv")?,
            volubilis: file("volubilis.tsv")?,
            tnc_unigram: file("tnc-unigram.tsv")?,
            tnc_bigram: file("tnc-bigram.tsv")?,
            vistec_unigram: file("vistec-unigram.tsv")?,
            vistec_bigram: file("vistec-bigram.tsv")?,
        })
    }
}

fn counts(
    unigram_name: &str,
    unigram: &str,
    bigram_name: &str,
    bigram: &str,
) -> Result<Counts, String> {
    let mut counts = Counts::default();
    for row in tsv::parse(unigram_name, unigram, UNIGRAM_HEADER)? {
        let count = tsv::count(unigram_name, row[1])?;
        if row[0] == crate::candidates::FINGERPRINT_ROW {
            counts.candidates = Some(count);
        } else if row[0].is_empty() {
            // The tokens of the words not listed.
            counts.rest += count;
        } else {
            counts.words.push((row[0].to_string(), count));
        }
    }
    let token = |t: &str| (!t.is_empty()).then(|| t.to_string());
    for row in tsv::parse(bigram_name, bigram, BIGRAM_HEADER)? {
        let count = tsv::count(bigram_name, row[2])?;
        if row[0].is_empty() && row[1].is_empty() {
            // Boundary next to boundary: the number of sentences.
            counts.sentences += count;
        } else {
            counts.pairs.push((token(row[0]), token(row[1]), count));
        }
    }
    Ok(counts)
}

/// Parses the snapshots. Fails on a wrong header, a short row or a bad count, naming the file.
pub fn parse(texts: &Texts) -> Result<Sources, String> {
    let mut sources = Sources::default();
    for row in tsv::parse("words.tsv", &texts.words, WORDS_HEADER)? {
        if row[1] == "abbreviation" {
            sources.abbreviations.insert(row[0].to_string());
        } else {
            sources.words.push(row[0].to_string());
        }
    }
    sources.words.dedup();
    for row in tsv::parse("extra.tsv", &texts.extra, EXTRA_HEADER)? {
        sources.extra.push(ExtraRow {
            word: row[0].to_string(),
            ipa: row[1].to_string(),
            tones: tones(row[0], row[2])?,
            formal: tsv::count("extra.tsv", row[3])?,
            casual: tsv::count("extra.tsv", row[4])?,
        });
    }
    for row in tsv::parse("wiktionary.tsv", &texts.wiktionary, WIKTIONARY_HEADER)? {
        sources.wiktionary.push(WiktionaryRow {
            word: row[0].to_string(),
            respelling: row[3].to_string(),
            ipa: row[4].to_string(),
            tags: row[5]
                .split(',')
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect(),
        });
    }
    for row in tsv::parse("volubilis.tsv", &texts.volubilis, VOLUBILIS_HEADER)? {
        sources
            .volubilis
            .push((row[0].to_string(), row[1].to_string()));
    }
    sources.formal = counts(
        "tnc-unigram.tsv",
        &texts.tnc_unigram,
        "tnc-bigram.tsv",
        &texts.tnc_bigram,
    )?;
    sources.casual = counts(
        "vistec-unigram.tsv",
        &texts.vistec_unigram,
        "vistec-bigram.tsv",
        &texts.vistec_bigram,
    )?;
    Ok(sources)
}

/// The `tones` field of an `extra.tsv` row: one digit for each syllable, as they are typed
/// (`kunchai_core::phon::Tone::id`), or empty.
fn tones(word: &str, field: &str) -> Result<Vec<Tone>, String> {
    field
        .bytes()
        .map(|digit| {
            digit
                .checked_sub(b'0')
                .and_then(Tone::from_id)
                .ok_or_else(|| {
                    format!("extra.tsv: the tones `{field}` of `{word}` are not digits 0 to 4")
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            words: "word\ttag\nกค\tabbreviation\nกค\tword\nคน\tword\nไทย\tcountry\nไทย\tword\n"
                .into(),
            extra: format!(
                "{EXTRA_HEADER}\nป่ะ\t/paʔ˨˩/\t\t0\t500\tchat question particle\nแชท\t\t3\t0\t0\tchat, said high\n"
            ),
            wiktionary: "word\tedition\tn\trespelling\tipa\ttags\nคน\ten\t0\tคน\t/kʰon˧/\t\nคุณ\tth\t1\tคุน-นะ-\t/kʰun˧.na˦˥./\tbound,poetic\n".into(),
            volubilis: "word\trespelling\nอนาคต\tอะ-นา-คด\n".into(),
            tnc_unigram: "word\tcount\n\t5\n#candidates\t77\nคน\t10\n".into(),
            tnc_bigram: "prev\tnext\tcount\n\t\t12\n\tคน\t9\nคน\t\t8\n".into(),
            vistec_unigram: "word\tcount\nคน\t3\n".into(),
            vistec_bigram: "prev\tnext\tcount\nคน\tคน\t2\n".into(),
        }
    }

    #[test]
    fn reads_every_snapshot() {
        let sources = parse(&texts()).unwrap();
        assert_eq!(sources.words, ["กค", "คน", "ไทย"]);
        assert_eq!(sources.abbreviations.iter().collect::<Vec<_>>(), ["กค"]);
        assert_eq!(sources.extra[0].word, "ป่ะ");
        assert_eq!(sources.extra[0].casual, 500);
        assert!(sources.extra[0].tones.is_empty());
        assert_eq!(sources.extra[1].tones, [Tone::High]);
        assert_eq!(sources.wiktionary[1].tags, ["bound", "poetic"]);
        assert_eq!(sources.wiktionary[0].ipa, "/kʰon˧/");
        assert_eq!(sources.volubilis[0].1, "อะ-นา-คด");
        assert_eq!(
            sources.formal.pairs,
            [
                (None, Some("คน".to_string()), 9),
                (Some("คน".to_string()), None, 8)
            ]
        );
        assert_eq!(sources.casual.words, [("คน".to_string(), 3)]);
        // The empty-word row and the boundary-boundary row are sums, not entries.
        assert_eq!(sources.formal.words, [("คน".to_string(), 10)]);
        assert_eq!((sources.formal.rest, sources.formal.sentences), (5, 12));
        assert_eq!((sources.casual.rest, sources.casual.sentences), (0, 0));
        assert_eq!(
            (sources.formal.candidates, sources.casual.candidates),
            (Some(77), None)
        );
    }

    #[test]
    fn names_the_bad_file() {
        let mut bad = texts();
        bad.vistec_bigram = "prev\tnext\tcount\nคน\tคน\tมาก\n".into();
        assert!(parse(&bad).unwrap_err().contains("vistec-bigram.tsv"));
        let mut bad = texts();
        bad.extra = "word\tipa\n".into();
        assert!(parse(&bad).unwrap_err().contains("extra.tsv"));
        for tones in ["5", "3a", " 3"] {
            let mut bad = texts();
            bad.extra = format!("{EXTRA_HEADER}\nแชท\t\t{tones}\t0\t0\tchat\n");
            assert!(parse(&bad).unwrap_err().contains("the tones"), "{tones}");
        }
    }
}
