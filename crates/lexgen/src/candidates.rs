//! The candidate words: every pure Thai-script word of `words.tsv` and `extra.tsv`. The build
//! reads only these, and the count snapshots keep counts only for these, so both take the set
//! from here. The count snapshots record the set's fingerprint in a row of their own, so a
//! build can tell when they were made for another set of words (see data/SOURCES.md).

use std::collections::BTreeSet;

/// The first field of the unigram-snapshot row that holds the fingerprint (in the count
/// field) of the candidates the snapshot was made for.
pub const FINGERPRINT_ROW: &str = "#candidates";

/// The candidates among the words of `words.tsv` and `extra.tsv`.
pub fn candidates<'a>(
    words: impl IntoIterator<Item = &'a str>,
    extra: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<&'a str> {
    words
        .into_iter()
        .chain(extra)
        .filter(|w| crate::tsv::is_thai_word(w))
        .collect()
}

/// A 64-bit FNV-1a hash of the candidates in byte order, each followed by a line feed.
pub fn fingerprint<'a>(candidates: impl IntoIterator<Item = &'a str>) -> u64 {
    let sorted: BTreeSet<&str> = candidates.into_iter().collect();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for word in sorted {
        for byte in word.bytes().chain(*b"\n") {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_and_its_fingerprint() {
        let set = candidates(["คน", "ok", "มา"], ["คน", "ป่ะ"]);
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), ["คน", "ป่ะ", "มา"]);
        assert_eq!(
            fingerprint(set.iter().copied()),
            fingerprint(["มา", "ป่ะ", "คน"])
        );
        assert_ne!(fingerprint(["คน", "มา"]), fingerprint(["คน", "มา", "ณ"]));
        assert_ne!(fingerprint(["คนมา"]), fingerprint(["คน", "มา"]));
    }
}
