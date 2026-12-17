//! The real `eval/gold.tsv` keeps to its format and still holds what docs/spec.md says it
//! holds.

use kunchai_cli::eval::{self, Gates};
use kunchai_cli::gold::{self, Case, GateClass, Kind};
use kunchai_core::toy::ToyEngine;
use std::path::PathBuf;

fn gold_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../eval/gold.tsv")
}

/// Every case of the real set. Panics with every bad line and its number if the file breaks
/// a rule: the format, exactly one gate class and one kind per line, equal piece counts,
/// Latin letters and apostrophes on one side and Thai letters on the other, and no Latin
/// string with two expectations unless both lines are `stretch`.
fn real_cases() -> Vec<Case> {
    let path = gold_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("CAUSE: cannot read {}: {e}", path.display()));
    gold::parse(&text).unwrap_or_else(|errors| {
        let listed: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
        panic!(
            "CAUSE: {} has {} bad lines:\n{}",
            path.display(),
            errors.len(),
            listed.join("\n")
        )
    })
}

/// The user's own examples, from the table in docs/spec.md, "The user's spelling".
const USER_EXAMPLES: &[(&str, &str)] = &[
    ("kon", "คน"),
    ("narak", "น่ารัก"),
    ("kraikinkaikai", "ใครกินไข่ไก่"),
    ("kunmaechop", "คุณแม่ชอบ"),
    ("anakot", "อนาคต"),
    ("kunmae", "คุณแม่"),
    ("lokpaiprasat", "โรคปลายประสาท"),
    ("popainai", "พ่อไปไหน"),
    ("mainaloei", "ไม่น่าเลย"),
    ("taksin", "ทักษิณ"),
    ("thaksin", "ทักษิณ"),
    ("wannee penngaibang ngannakmai", "วันนี้ เป็นไงบ้าง งานหนักไหม"),
    ("jor", "เจอ"),
    ("maha noydi", "มาหา หน่อยดิ"),
    ("doo meow tee hong rao pa", "ดู เหมียว ที่ ห้อง เรา ป่ะ"),
    ("angkrit", "อังกฤษ"),
    ("yipun", "ญี่ปุ่น"),
];

/// The three examples the spec marks as slips. They are tracked, not gated.
const SLIPS: &[(&str, &str)] = &[
    ("wainee", "วันนี้"),
    ("mankoimainaerok", "มันก็ไม่แน่หรอก"),
    ("yay", "อยาก"),
];

#[test]
fn the_real_set_parses() {
    assert!(!real_cases().is_empty());
}

#[test]
fn the_user_cases_are_exactly_the_examples_in_the_spec() {
    let cases = real_cases();
    let user: Vec<(&str, &str)> = cases
        .iter()
        .filter(|case| case.class == GateClass::User)
        .map(|case| (case.latin.as_str(), case.thai.as_str()))
        .collect();
    assert_eq!(user, USER_EXAMPLES);
    let leading: Vec<GateClass> = cases[..USER_EXAMPLES.len()]
        .iter()
        .map(|case| case.class)
        .collect();
    assert!(
        leading.iter().all(|class| *class == GateClass::User),
        "the user's examples come first in the file"
    );
}

#[test]
fn the_slips_are_tracked_as_stretch() {
    let cases = real_cases();
    for (latin, thai) in SLIPS {
        let found: Vec<&Case> = cases.iter().filter(|case| case.latin == *latin).collect();
        assert_eq!(found.len(), 1, "`{latin}` should be on exactly one line");
        assert_eq!(found[0].thai, *thai);
        assert_eq!(found[0].class, GateClass::Stretch, "`{latin}` is a slip");
    }
}

#[test]
fn the_set_is_as_large_as_the_gates_need() {
    let cases = real_cases();
    let count = |class: GateClass| cases.iter().filter(|case| case.class == class).count();
    assert!(
        count(GateClass::Must) >= 300,
        "{} must cases",
        count(GateClass::Must)
    );
    assert!(
        cases.len() - count(GateClass::User) - SLIPS.len() >= 350,
        "{} cases beyond the user's own",
        cases.len() - count(GateClass::User) - SLIPS.len()
    );
    for kind in Kind::ALL {
        let must_of_kind = cases
            .iter()
            .filter(|case| case.kind == kind && case.class == GateClass::Must)
            .count();
        assert!(
            must_of_kind >= 10,
            "{must_of_kind} must cases of kind {}",
            kind.tag()
        );
    }
}

#[test]
fn the_real_set_runs_through_an_engine_that_knows_a_dozen_words() {
    let cases = real_cases();
    let report = eval::run(&ToyEngine::new(), &cases);
    assert_eq!(report.outcomes.len(), cases.len());
    // The toy engine knows `kon`, `narak` and `kunmae` under exactly these spellings.
    for latin in ["kon", "narak", "kunmae", "kunmaechop"] {
        let outcome = report
            .outcomes
            .iter()
            .find(|outcome| outcome.case.latin == latin)
            .unwrap_or_else(|| panic!("`{latin}` is in the set"));
        assert!(outcome.first, "`{latin}` gave {}", outcome.got);
    }
    let gates = Gates::of(&report);
    assert!(!gates.met(), "a dozen words cannot meet the gates");
    assert_eq!(gates.user.cases, USER_EXAMPLES.len());
    assert!(gates.must.first < gates.must.cases / 10);
}
