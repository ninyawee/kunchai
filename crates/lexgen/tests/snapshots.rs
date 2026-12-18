//! Checks the committed snapshots in `data/sources/`: each has its header, sorted unique rows
//! of the right width, the pair thresholds data/SOURCES.md records, and together they hold
//! every word of the user's examples in docs/spec.md.

use std::collections::BTreeSet;
use std::path::PathBuf;

fn sources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/sources")
}

fn read(name: &str) -> String {
    let path = sources().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

const FILES: &[(&str, &str)] = &[
    ("words.tsv", "word\ttag"),
    ("wiktionary.tsv", "word\tedition\tn\trespelling\tipa\ttags"),
    ("volubilis.tsv", "word\trespelling"),
    ("extra.tsv", "word\tipa\ttones\tformal\tcasual\tnote"),
    ("tnc-unigram.tsv", "word\tcount"),
    ("tnc-bigram.tsv", "prev\tnext\tcount"),
    ("vistec-unigram.tsv", "word\tcount"),
    ("vistec-bigram.tsv", "prev\tnext\tcount"),
];

/// The rows of a snapshot, split into fields, after checking its header and row widths.
fn rows(name: &str) -> Vec<Vec<String>> {
    let text = read(name);
    let header = FILES.iter().find(|(f, _)| *f == name).unwrap().1;
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header), "{name}: header");
    let width = header.split('\t').count();
    lines
        .enumerate()
        .map(|(i, line)| {
            let fields: Vec<String> = line.split('\t').map(str::to_string).collect();
            assert_eq!(fields.len(), width, "{name}: line {}", i + 2);
            fields
        })
        .collect()
}

fn is_thai_word(word: &str) -> bool {
    !word.is_empty() && word.chars().all(kunchai_core::thai::is_word_char)
}

#[test]
fn every_snapshot_is_sorted_and_unique() {
    for (name, _) in FILES {
        let text = read(name);
        let body: Vec<&str> = text.lines().skip(1).collect();
        assert!(!body.is_empty(), "{name} has no rows");
        for pair in body.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{name}: `{}` is not before `{}`",
                pair[0],
                pair[1]
            );
        }
        assert!(text.ends_with('\n'), "{name}: last line has no LF");
        rows(name);
    }
}

#[test]
fn every_snapshot_file_is_known() {
    let mut on_disk: Vec<String> = std::fs::read_dir(sources())
        .expect("data/sources is readable")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    on_disk.sort();
    let mut known: Vec<String> = FILES.iter().map(|(f, _)| f.to_string()).collect();
    known.sort();
    assert_eq!(on_disk, known);
}

#[test]
fn words_are_thai_script_only() {
    for row in rows("words.tsv") {
        assert!(is_thai_word(&row[0]), "words.tsv: `{}`", row[0]);
        assert!(
            ["word", "country", "province", "abbreviation"].contains(&row[1].as_str()),
            "words.tsv: tag `{}`",
            row[1]
        );
    }
    for name in ["tnc-unigram.tsv", "vistec-unigram.tsv"] {
        let rows = rows(name);
        // The first row has an empty word: the tokens of every word not listed. The second
        // records the candidates the counts were kept for.
        assert!(
            rows[0][0].is_empty(),
            "{name}: no row for the unlisted words"
        );
        assert_eq!(rows[1][0], "#candidates", "{name}: no fingerprint row");
        for row in &rows {
            row[1].parse::<u64>().expect("a count");
        }
        for row in &rows[2..] {
            assert!(is_thai_word(&row[0]), "{name}: `{}`", row[0]);
        }
    }
    for row in rows("extra.tsv") {
        assert!(is_thai_word(&row[0]), "extra.tsv: `{}`", row[0]);
        assert!(
            row[1].is_empty() || (row[1].starts_with('/') && row[1].ends_with('/')),
            "extra.tsv: IPA of `{}` is not /…/",
            row[0]
        );
        assert!(
            row[2].bytes().all(|digit| (b'0'..=b'4').contains(&digit)),
            "extra.tsv: tones of `{}` are not digits 0 to 4",
            row[0]
        );
        row[3].parse::<u64>().expect("a formal count");
        row[4].parse::<u64>().expect("a casual count");
        assert!(!row[5].is_empty(), "extra.tsv: `{}` has no note", row[0]);
    }
}

#[test]
fn pair_counts_meet_their_thresholds() {
    for (name, min) in [("tnc-bigram.tsv", 5), ("vistec-bigram.tsv", 2)] {
        let rows = rows(name);
        // The first row, boundary next to boundary, holds the number of sentences.
        assert!(
            rows[0][0].is_empty() && rows[0][1].is_empty(),
            "{name}: no sentence count"
        );
        let sentences: u64 = rows[0][2].parse().expect("a count");
        let (mut starts, mut ends) = (0, 0);
        for row in &rows[1..] {
            let count: u64 = row[2].parse().expect("a count");
            assert!(count >= min, "{name}: {row:?} is below {min}");
            assert!(
                !(row[0].is_empty() && row[1].is_empty()),
                "{name}: a second sentence count"
            );
            for token in &row[..2] {
                assert!(token.is_empty() || is_thai_word(token), "{name}: `{token}`");
            }
            if row[0].is_empty() {
                starts += count;
            }
            if row[1].is_empty() {
                ends += count;
            }
        }
        assert!(
            starts > 0 && ends > 0,
            "{name} has no sentence-boundary pairs"
        );
        assert!(
            sentences >= starts && sentences >= ends,
            "{name}: {sentences} sentences, fewer than the kept boundary pairs ({starts}, {ends})"
        );
    }
}

/// The words of `words.tsv` and `extra.tsv`: the only words the build can use counts of.
fn candidates() -> BTreeSet<String> {
    let mut candidates: BTreeSet<String> = rows("words.tsv")
        .into_iter()
        .map(|r| r[0].clone())
        .collect();
    candidates.extend(rows("extra.tsv").into_iter().map(|r| r[0].clone()));
    candidates
}

#[test]
fn count_snapshots_hold_only_candidate_words() {
    let candidates = candidates();
    for name in ["tnc-unigram.tsv", "vistec-unigram.tsv"] {
        let strays: Vec<String> = rows(name)
            .into_iter()
            .skip(2)
            .map(|r| r[0].clone())
            .filter(|w| !candidates.contains(w))
            .take(5)
            .collect();
        assert!(
            strays.is_empty(),
            "{name} counts non-candidates: {strays:?}"
        );
    }
    for name in ["tnc-bigram.tsv", "vistec-bigram.tsv"] {
        let strays: Vec<Vec<String>> = rows(name)
            .into_iter()
            .filter(|r| {
                r[..2]
                    .iter()
                    .any(|t| !t.is_empty() && !candidates.contains(t))
            })
            .take(5)
            .collect();
        assert!(
            strays.is_empty(),
            "{name} has pairs of non-candidates: {strays:?}"
        );
    }
}

#[test]
fn the_users_example_words_are_candidates() {
    let candidates = candidates();
    let examples = [
        "คน",
        "น่ารัก",
        "ใคร",
        "กิน",
        "ไข่",
        "ไก่",
        "ไข่ไก่",
        "คุณ",
        "แม่",
        "คุณแม่",
        "ชอบ",
        "อนาคต",
        "โรค",
        "ปลาย",
        "ประสาท",
        "ปลายประสาท",
        "พ่อ",
        "ไป",
        "ไหน",
        "ไม่",
        "น่า",
        "เลย",
        "ทักษิณ",
        "วันนี้",
        "เป็น",
        "ไง",
        "บ้าง",
        "งาน",
        "หนัก",
        "ไหม",
        "เจอ",
        "มา",
        "หา",
        "มาหา",
        "หน่อย",
        "ดิ",
        "ดู",
        "เหมียว",
        "ที่",
        "ห้อง",
        "เรา",
        "ป่ะ",
        "อังกฤษ",
        "ญี่ปุ่น",
        "มัน",
        "ก็",
        "แน่",
        "หรอก",
        "อยาก",
    ];
    let missing: Vec<&str> = examples
        .iter()
        .copied()
        .filter(|w| !candidates.contains(*w))
        .collect();
    assert!(
        missing.is_empty(),
        "not in words.tsv or extra.tsv: {missing:?}"
    );
}

/// What the size limit protects: every clone downloads every committed version of these files,
/// so each re-snapshot adds roughly a fifth of their size (sorted TSV compresses about five to
/// one) to the history forever; and no single file may come near GitHub's 50 MB warning or its
/// 100 MB refusal. 40 MB is 29.6 MB today (TNC pairs down to 5) with room for a second casual
/// corpus or a lower casual threshold, and about 8 MB of history per full re-snapshot. A change
/// that needs more should cut rows the build never reads first (see data/SOURCES.md).
const SNAPSHOTS_MAX_BYTES: u64 = 40_000_000;

/// No single snapshot may pass this: under half of GitHub's 50 MB warning.
const SNAPSHOT_FILE_MAX_BYTES: u64 = 20_000_000;

#[test]
fn snapshots_stay_under_their_size_limits() {
    let mut total = 0;
    for (name, _) in FILES {
        let size = std::fs::metadata(sources().join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .len();
        assert!(
            size < SNAPSHOT_FILE_MAX_BYTES,
            "{name} holds {size} bytes, over {SNAPSHOT_FILE_MAX_BYTES}"
        );
        total += size;
    }
    assert!(
        total < SNAPSHOTS_MAX_BYTES,
        "data/sources holds {total} bytes, over {SNAPSHOTS_MAX_BYTES}"
    );
}
