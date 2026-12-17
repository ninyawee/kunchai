//! What the engine learns from the user's picks, and what it must not.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::{Lex, after, convert, first, full};
use kunchai_core::convert::{Candidate, CandidateWord, Convert, LeftContext};
use kunchai_core::engine::Engine;

/// Converts and commits the reading with this text, as a session does.
fn pick(engine: &mut Engine, latin: &str, text: &str) {
    let conversion = convert(engine, latin);
    let all = conversion.full.iter().chain(&conversion.prefix);
    let candidate = all
        .clone()
        .find(|candidate| candidate.text == text)
        .unwrap_or_else(|| panic!("`{latin}` does not offer `{text}`"))
        .clone();
    engine.learn(latin, &candidate, None);
}

fn forest_aunt_or_particle() -> Lex {
    Lex::new()
        .word("ป่า", "pa:", 800)
        .word("ป้า", "pa:", 150)
        .word("ป่ะ", "pa", 20)
        .word("ไป", "pay", 3000)
        .word("ใน", "nay", 2500)
        .pair("ใน", "ป่า", 600)
}

#[test]
fn a_word_picked_twice_for_a_spelling_is_first_for_it() {
    let mut engine = forest_aunt_or_particle().engine();
    assert_eq!(full(&engine, "pa"), ["ป่า", "ป้า", "ป่ะ"]);
    pick(&mut engine, "pa", "ป่ะ");
    // One pick moves it up, not to the top.
    assert_eq!(full(&engine, "pa"), ["ป่า", "ป่ะ", "ป้า"]);
    pick(&mut engine, "pa", "ป่ะ");
    assert_eq!(full(&engine, "pa"), ["ป่ะ", "ป่า", "ป้า"]);
    // Case and apostrophes are not part of the spelling.
    assert_eq!(first(&engine, "PA"), "ป่ะ");
    // Another spelling of the same word was not picked and is ranked as before.
    assert_eq!(first(&engine, "paa"), "ป่า");
}

#[test]
fn the_costs_stay_in_the_order_of_the_list() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    let conversion = convert(&engine, "pa");
    for pair in conversion.full.windows(2) {
        assert!(pair[0].cost <= pair[1].cost);
    }
}

#[test]
fn a_remembered_word_is_also_preferred_inside_a_longer_buffer() {
    let mut engine = forest_aunt_or_particle().engine();
    assert_eq!(first(&engine, "paipa"), "ไปป่า");
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    assert_eq!(first(&engine, "paipa"), "ไปป่ะ");
    // It is a preference among the words on those letters, not a rule: where the word
    // before was seen with the other word, that still wins.
    assert_eq!(first(&engine, "naipa"), "ในป่า");
    // Alone, the pick holds whatever came before: the user chose it for exactly this.
    assert_eq!(engine.convert("pa", &after("ใน")).full[0].text, "ป่ะ");
}

#[test]
fn remembering_the_usual_word_changes_nothing() {
    let mut engine = forest_aunt_or_particle().engine();
    let before = (convert(&engine, "paipa"), convert(&engine, "pa"));
    for _ in 0..5 {
        pick(&mut engine, "pa", "ป่า");
        pick(&mut engine, "pai", "ไป");
    }
    assert_eq!((convert(&engine, "paipa"), convert(&engine, "pa")), before);
}

#[test]
fn a_new_favourite_takes_over_once_it_is_picked_twice_as_often() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป้า");
    assert_eq!(first(&engine, "pa"), "ป่ะ");
    pick(&mut engine, "pa", "ป้า");
    // Two each: neither is the favourite, and both are ahead of the word never picked.
    assert_eq!(full(&engine, "pa")[2], "ป่า");
    pick(&mut engine, "pa", "ป้า");
    pick(&mut engine, "pa", "ป้า");
    assert_eq!(first(&engine, "pa"), "ป้า");
}

fn come_to_see() -> Lex {
    Lex::new()
        .word("มหา", "ma.ha:", 500)
        .word("มา", "ma:", 3000)
        .word("หา", "ha:", 800)
}

#[test]
fn a_phrase_picked_twice_for_its_letters_is_first_for_them() {
    let mut engine = come_to_see().engine();
    assert_eq!(full(&engine, "maha"), ["มหา", "มาหา"]);
    pick(&mut engine, "maha", "มาหา");
    assert_eq!(first(&engine, "maha"), "มหา");
    pick(&mut engine, "maha", "มาหา");
    assert_eq!(full(&engine, "maha"), ["มาหา", "มหา"]);
    // The phrase is remembered for its own letters only.
    assert_eq!(first(&engine, "mahamaha"), "มหามหา");
    // Its words were recorded one by one as well.
    assert!(engine.export_memory().contains("ma\tมา\t2\t"));
    assert!(engine.export_memory().contains("ha\tหา\t2\t"));
}

#[test]
fn memory_never_adds_a_word_the_buffer_cannot_spell() {
    let mut engine = forest_aunt_or_particle().engine();
    let wrong = |text: &str| Candidate {
        text: text.to_string(),
        latin_len: 2,
        words: vec![CandidateWord {
            text: text.to_string(),
            latin: 0..2,
        }],
        cost: 0.0,
    };
    for _ in 0..3 {
        // ไป is a word, but `pa` does not spell it; the last is no word at all.
        engine.learn("pa", &wrong("ไป"), None);
        engine.learn("pa", &wrong("แมว"), None);
    }
    let conversion = convert(&engine, "pa");
    assert_eq!(kit::texts(&conversion.full), ["ป่า", "ป้า", "ป่ะ"]);
    assert!(conversion.prefix.is_empty());
    // A word the lexicon does not have is not even recorded.
    assert!(!engine.export_memory().contains("แมว"));
}

#[test]
fn a_pick_that_does_not_fit_the_buffer_is_ignored() {
    let mut engine = forest_aunt_or_particle().engine();
    let misfit = Candidate {
        text: "ป่ะ".into(),
        latin_len: 9,
        words: vec![CandidateWord {
            text: "ป่ะ".into(),
            latin: 4..9,
        }],
        cost: 0.0,
    };
    engine.learn("pa", &misfit, None);
    let raw_latin = Candidate {
        text: "pa".into(),
        latin_len: 2,
        words: Vec::new(),
        cost: 0.0,
    };
    engine.learn("pa", &raw_latin, None);
    assert_eq!(engine.export_memory(), "");
}

#[test]
fn memory_survives_export_and_import() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "paipa", "ไปป่ะ");
    let text = engine.export_memory();
    assert_eq!(text, "pa\tป่ะ\t3\t3\npai\tไป\t1\t2\npaipa\tไปป่ะ\t1\t4\n");

    let mut restored = forest_aunt_or_particle().engine();
    assert_eq!(restored.export_memory(), "");
    restored.import_memory(&text);
    assert_eq!(restored.export_memory(), text);
    for latin in ["pa", "paipa", "naipa", "pai"] {
        assert_eq!(
            convert(&restored, latin),
            convert(&engine, latin),
            "{latin}"
        );
    }
    assert_eq!(first(&restored, "pa"), "ป่ะ");

    // Lines that are not memory are skipped, and importing replaces what was there.
    restored.import_memory("nonsense\nkon\tคน\n\u{0}\t\t\t\n");
    assert_eq!(restored.export_memory(), "");
    assert_eq!(first(&restored, "pa"), "ป่า");
}

#[test]
fn the_user_context_does_not_leak_between_engines() {
    let mut taught = forest_aunt_or_particle().engine();
    let untaught = forest_aunt_or_particle().engine();
    pick(&mut taught, "pa", "ป่ะ");
    pick(&mut taught, "pa", "ป่ะ");
    assert_eq!(first(&untaught, "pa"), "ป่า");
    assert_eq!(
        untaught.convert("pa", &LeftContext::default()),
        forest_aunt_or_particle()
            .engine()
            .convert("pa", &LeftContext::default())
    );
}
