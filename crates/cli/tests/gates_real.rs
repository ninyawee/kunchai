//! The spec's gates on the real lexicon (docs/spec.md, "Evaluation"): `data/lexicon.bin`
//! against `eval/gold.tsv`.
//!
//! Besides the spec's thresholds, two ratchets sit one point under what was measured when
//! they were set, so a change that loses ranking quality fails here and has to say why. The
//! `user` cases that are not first are listed by name with the reason each is not, so the
//! list can only shrink on purpose.

use kunchai_cli::eval::{self, MUST_FIRST_PERCENT, MUST_TOP3_PERCENT};
use kunchai_cli::gold::GateClass;
use kunchai_cli::run_gates;
use kunchai_core::engine::Engine;
use std::path::PathBuf;

/// `must` cases first, measured at 95.6% (1054 of 1103) when this was set.
const MUST_FIRST_RATCHET: f64 = 94.5;

/// `must` cases in the first three, measured at 99.6% (1099 of 1103) when this was set.
const MUST_TOP3_RATCHET: f64 = 98.6;

/// The `user` cases that are not the first candidate, and why. Each one fixed comes off
/// this list; nothing may join it.
const USER_NOT_FIRST: &[(&str, &str)] = &[
    (
        "kraikinkaikai",
        "ไก่ไข่ (laying hens) is a seen pair, while ไข่ไก่ after กิน is unseen and the compound is rare as a corpus token",
    ),
    (
        "popainai",
        "พอ is likelier than พ่อ at a sentence start and before ไป; only the word after ไป, which a pair model cannot see, tells them apart",
    ),
    (
        "wannee penngaibang ngannakmai",
        "หนัก ไหม is seen 6 times in the Thai National Corpus, under the kept threshold of 12, so ใหม่ wins on its own count",
    ),
    (
        "maha noydi",
        "maha is its own buffer, and as a whole sentence มหา is likelier than มา หา; หน่อยดิ, which settles it, is in the next buffer",
    ),
];

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn lexicon_path() -> PathBuf {
    let path = repo("data/lexicon.bin");
    assert!(
        path.is_file(),
        "CAUSE: {} is missing. Build it first, from the repo root: cargo run --release -p kunchai-lexgen -- build",
        path.display()
    );
    path
}

#[test]
fn the_real_lexicon_meets_the_spec_gates_and_the_ratchets() {
    let gates = run_gates(&lexicon_path(), &repo("eval/gold.tsv"))
        .unwrap_or_else(|why| panic!("CAUSE: the gates could not be run: {why}"));
    let must = gates.must;
    let first = must.first_percent().expect("the set has must cases");
    let top3 = must.top3_percent().expect("the set has must cases");
    assert!(
        gates.must_first_met(),
        "CAUSE: must first {first:.1}% is under the spec's {MUST_FIRST_PERCENT}%"
    );
    assert!(
        gates.must_top3_met(),
        "CAUSE: must in the first three {top3:.1}% is under the spec's {MUST_TOP3_PERCENT}%"
    );
    assert!(
        first >= MUST_FIRST_RATCHET,
        "CAUSE: must first fell to {first:.1}% ({} of {}), under the ratchet of {MUST_FIRST_RATCHET}%",
        must.first,
        must.cases
    );
    assert!(
        top3 >= MUST_TOP3_RATCHET,
        "CAUSE: must in the first three fell to {top3:.1}% ({} of {}), under the ratchet of {MUST_TOP3_RATCHET}%",
        must.top3,
        must.cases
    );
}

#[test]
fn the_user_cases_not_first_are_exactly_the_listed_ones() {
    let bytes = std::fs::read(lexicon_path()).expect("the lexicon is readable");
    let engine = Engine::new(&bytes).expect("the lexicon loads");
    let cases = eval::load(&repo("eval/gold.tsv")).unwrap_or_else(|why| panic!("CAUSE: {why}"));
    let report = eval::run(&engine, &cases);
    let not_first: Vec<&str> = report
        .failures()
        .filter(|outcome| outcome.case.class == GateClass::User)
        .map(|outcome| outcome.case.latin.as_str())
        .collect();
    let listed: Vec<&str> = USER_NOT_FIRST.iter().map(|(latin, _)| *latin).collect();
    let joined: Vec<&str> = not_first
        .iter()
        .copied()
        .filter(|latin| !listed.contains(latin))
        .collect();
    let fixed: Vec<&str> = listed
        .iter()
        .copied()
        .filter(|latin| !not_first.contains(latin))
        .collect();
    assert!(
        joined.is_empty(),
        "CAUSE: these user cases are no longer first: {}",
        joined.join(", ")
    );
    assert!(
        fixed.is_empty(),
        "CAUSE: these user cases are first now; take them off USER_NOT_FIRST: {}",
        fixed.join(", ")
    );
}
