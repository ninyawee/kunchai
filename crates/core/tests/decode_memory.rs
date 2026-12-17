//! What the engine learns from the user's picks, and what it must not.
//!
//! The session tells the engine only about deliberate picks: a row that is not the first,
//! with the first row as what it was picked over (`Convert::learn`). `pick` does the same.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::{Lex, after, convert, first, full};
use kunchai_core::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use kunchai_core::engine::Engine;
use kunchai_core::memory::UserMemory;

/// Converts with `left` and commits the reading with this text, as a session does: picking
/// the first row teaches nothing, and any other row is learned over the first.
fn pick_after(engine: &mut Engine, latin: &str, left: &LeftContext, text: &str) {
    let conversion = engine.convert(latin, left);
    let all = conversion.full.iter().chain(&conversion.prefix);
    let candidate = all
        .clone()
        .find(|candidate| candidate.text == text)
        .unwrap_or_else(|| panic!("`{latin}` does not offer `{text}`"))
        .clone();
    let over = conversion
        .full
        .first()
        .or(conversion.prefix.first())
        .cloned();
    if over.as_ref() == Some(&candidate) {
        return;
    }
    engine.learn(latin, left, &candidate, over.as_ref());
}

fn pick(engine: &mut Engine, latin: &str, text: &str) {
    pick_after(engine, latin, &LeftContext::default(), text);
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
fn picking_the_first_row_teaches_nothing() {
    let mut engine = forest_aunt_or_particle().engine();
    for latin in ["pa", "paipa", "naipa"] {
        let conversion = convert(&engine, latin);
        let best = &conversion.full[0];
        engine.learn(latin, &LeftContext::default(), best, Some(best));
    }
    assert_eq!(engine.export_memory(), "");
}

#[test]
fn only_the_words_the_engine_got_wrong_are_remembered_after_the_word_before() {
    let mut engine = forest_aunt_or_particle().engine();
    assert_eq!(first(&engine, "paipa"), "ไปป่า");
    pick(&mut engine, "paipa", "ไปป่ะ");
    // ไป was right, so only ป่ะ is remembered, and only after ไป.
    let memory = engine.export_memory();
    assert_eq!(memory.lines().count(), 1, "{memory}");
    assert!(memory.starts_with("pa\tไป\tป่ะ\t1\t"), "{memory}");
    pick(&mut engine, "paipa", "ไปป่ะ");
    assert_eq!(first(&engine, "paipa"), "ไปป่ะ");
    // Not after other words, nor alone.
    assert_eq!(first(&engine, "pa"), "ป่า");
    assert_eq!(first(&engine, "naipa"), "ในป่า");
    // But after ไป when ไป was committed before the buffer.
    assert_eq!(engine.convert("pa", &after("ไป")).full[0].text, "ป่ะ");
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
fn a_word_picked_back_takes_over_again_in_two_picks() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    assert_eq!(first(&engine, "pa"), "ป่ะ");
    pick(&mut engine, "pa", "ป้า");
    pick(&mut engine, "pa", "ป้า");
    assert_eq!(first(&engine, "pa"), "ป้า");
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    assert_eq!(first(&engine, "pa"), "ป่ะ");
    // Each pick over a remembered word forgets it, so the memory does not pile up.
    assert_eq!(engine.memory().len(), 1, "{}", engine.export_memory());
}

#[test]
fn many_picks_of_the_usual_word_do_not_slow_a_new_pick() {
    let mut engine = forest_aunt_or_particle().engine();
    // A memory written by an older engine that learned every accept: ป่า many times, and a
    // stale entry for a word these letters cannot spell.
    engine.import_memory("pa\t\tป่า\t16\t800\t1\npa\t\tไป\t16\t800\t2\n");
    assert_eq!(engine.memory().len(), 2);
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    assert_eq!(first(&engine, "pa"), "ป่ะ");
}

#[test]
fn a_phrase_picked_twice_for_its_letters_is_first_for_them_and_kept_as_words() {
    let mut engine = come_to_see().engine();
    assert_eq!(full(&engine, "maha"), ["มหา", "มาหา"]);
    pick(&mut engine, "maha", "มาหา");
    pick(&mut engine, "maha", "มาหา");
    assert_eq!(full(&engine, "maha"), ["มาหา", "มหา"]);
    // Its words are remembered, each after the one before; the phrase is not.
    let memory = engine.export_memory();
    assert!(memory.contains("ma\t\tมา\t2\t"), "{memory}");
    assert!(memory.contains("ha\tมา\tหา\t2\t"), "{memory}");
    assert!(!memory.contains("มาหา"), "{memory}");
}

fn come_to_see() -> Lex {
    Lex::new()
        .word("มหา", "ma.ha:", 500)
        .word("มา", "ma:", 3000)
        .word("หา", "ha:", 800)
}

/// What reading `วันนี้` from `wanee` costs more than from `wannee`: the cost of typing the
/// shared `n` once.
fn sharing_gap(engine: &Engine) -> f32 {
    let left = LeftContext::default();
    let cost = |latin: &str| {
        engine
            .explain_text(latin, &left, "วันนี้")
            .expect("the buffer spells it")
            .total
    };
    cost("wanee") - cost("wannee")
}

#[test]
fn a_remembered_word_keeps_the_cost_of_sharing_its_last_consonant() {
    let lex = || {
        Lex::new()
            .word("วัน", "wan", 300)
            .word("หวาน", "wa:n", 900)
            .word("นี้", "ni:", 800)
            .word("วา", "wa:", 30)
    };
    let mut engine = lex().engine();
    let gap = sharing_gap(&engine);
    assert!(gap > 0.5, "{gap}");
    assert_eq!(first(&engine, "wan"), "หวาน");
    pick(&mut engine, "wan", "วัน");
    pick(&mut engine, "wan", "วัน");
    assert_eq!(first(&engine, "wan"), "วัน");
    assert!((sharing_gap(&engine) - gap).abs() < 1e-3);

    // The same when a host reports picks of a word that was first already.
    let mut engine = Lex::new()
        .word("วัน", "wan", 900)
        .word("วา", "wa:", 30)
        .word("นี้", "ni:", 800)
        .word("อี", "i:", 20)
        .engine();
    let gap = sharing_gap(&engine);
    let wan = convert(&engine, "wan").full[0].clone();
    engine.learn("wan", &LeftContext::default(), &wan, None);
    engine.learn("wan", &LeftContext::default(), &wan, None);
    assert!((sharing_gap(&engine) - gap).abs() < 1e-3);
}

/// After the picks, the conversion of every buffer in `buffers` whose letters hold none of
/// the remembered spellings is exactly what it was, and every first row that changed reads
/// a remembered word on its letters.
fn only_what_was_taught_moved(engine: &Engine, before: &[(String, Conversion)]) -> (usize, usize) {
    let memory = engine.memory();
    let spellings: Vec<String> = memory
        .export()
        .lines()
        .map(|line| line.split('\t').next().unwrap_or("").to_string())
        .collect();
    let (mut unrelated, mut changed) = (0, 0);
    for (latin, was) in before {
        let now = convert(engine, latin);
        if !spellings
            .iter()
            .any(|spelling| latin.contains(spelling.as_str()))
        {
            unrelated += 1;
            assert_eq!(&now, was, "`{latin}` holds nothing taught, yet changed");
            continue;
        }
        let (Some(new), Some(old)) = (now.full.first(), was.full.first()) else {
            continue;
        };
        if new.text != old.text {
            changed += 1;
            let taught = new.words.iter().any(|word| {
                let letters = UserMemory::spelling(&latin[word.latin.clone()]).unwrap_or_default();
                memory
                    .picks(&letters)
                    .iter()
                    .any(|pick| pick.text == word.text)
            });
            assert!(
                taught,
                "`{latin}` moved to {} with no taught word",
                new.text
            );
        }
    }
    (unrelated, changed)
}

#[test]
fn teaching_one_spelling_leaves_unrelated_buffers_as_they_were() {
    let lex = || {
        forest_aunt_or_particle()
            .word("มหา", "ma.ha:", 500)
            .word("มา", "ma:", 3000)
            .word("หา", "ha:", 800)
            .word("นา", "na:", 400)
    };
    let mut engine = lex().engine();
    let buffers = [
        "pa", "pai", "nai", "paipa", "naipa", "maha", "ma", "ha", "na", "naina", "paima", "mapai",
        "hana", "nama", "paa", "painai", "nainai", "nana",
    ];
    let before: Vec<(String, Conversion)> = buffers
        .iter()
        .map(|latin| (latin.to_string(), convert(&engine, latin)))
        .collect();
    for _ in 0..5 {
        pick(&mut engine, "pa", "ป่ะ");
        pick(&mut engine, "maha", "มาหา");
    }
    let (unrelated, changed) = only_what_was_taught_moved(&engine, &before);
    assert!(unrelated >= 4, "{unrelated}");
    assert!(changed >= 2, "{changed}");
}

#[test]
fn without_the_engines_first_choice_two_picks_still_make_a_word_first() {
    let mut engine = forest_aunt_or_particle().engine();
    let pa = convert(&engine, "pa");
    let particle = pa
        .full
        .iter()
        .find(|c| c.text == "ป่ะ")
        .expect("offered")
        .clone();
    engine.learn("pa", &LeftContext::default(), &particle, None);
    engine.learn("pa", &LeftContext::default(), &particle, None);
    assert_eq!(first(&engine, "pa"), "ป่ะ");
    // More of the same lifts it no further.
    let lift = engine.memory().picks("pa")[0].lift;
    engine.learn("pa", &LeftContext::default(), &particle, None);
    assert_eq!(engine.memory().picks("pa")[0].lift, lift);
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
        engine.learn("pa", &LeftContext::default(), &wrong("ไป"), None);
        engine.learn("pa", &LeftContext::default(), &wrong("แมว"), None);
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
    engine.learn("pa", &LeftContext::default(), &misfit, None);
    let raw_latin = Candidate {
        text: "pa".into(),
        latin_len: 2,
        words: Vec::new(),
        cost: 0.0,
    };
    engine.learn("pa", &LeftContext::default(), &raw_latin, None);
    assert_eq!(engine.export_memory(), "");
}

#[test]
fn memory_survives_export_and_import() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "pa", "ป่ะ");
    pick(&mut engine, "paipa", "ไปป้า");
    let text = engine.export_memory();
    assert_eq!(text.lines().count(), 2, "{text}");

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

    // Lines that are not memory are skipped, and importing replaces what was there; so are
    // the four-field lines of earlier versions, and entries for words the lexicon lacks.
    restored.import_memory("nonsense\nkon\tคน\npa\tป่ะ\t3\t3\npa\t\tแมว\t2\t100\t1\n");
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

#[test]
fn a_pick_made_after_a_word_is_learned_for_the_letters_it_was_made_on() {
    let mut engine = forest_aunt_or_particle().engine();
    pick_after(&mut engine, "pa", &after("ใน"), "ป่ะ");
    pick_after(&mut engine, "pa", &after("ใน"), "ป่ะ");
    assert_eq!(engine.convert("pa", &after("ใน")).full[0].text, "ป่ะ");
}

#[test]
fn committing_the_first_word_alone_keeps_what_was_taught_for_the_rest() {
    let mut engine = forest_aunt_or_particle().engine();
    pick(&mut engine, "paipa", "ไปป่ะ");
    pick(&mut engine, "paipa", "ไปป่ะ");
    assert_eq!(first(&engine, "paipa"), "ไปป่ะ");
    let taught = engine.export_memory();
    // Commit word by word: the row of ไป alone, over the first row, which agrees with it.
    let conversion = convert(&engine, "paipa");
    let alone = (conversion.prefix.iter())
        .find(|row| row.text == "ไป")
        .expect("ไป is offered alone")
        .clone();
    engine.learn(
        "paipa",
        &LeftContext::default(),
        &alone,
        conversion.full.first(),
    );
    assert_eq!(engine.export_memory(), taught);
    assert_eq!(first(&engine, "paipa"), "ไปป่ะ");
}

fn he_enter_or_rice() -> Lex {
    Lex::new()
        .word("เขา", "khaw", 3000)
        .word("เข้า", "khaw", 1500)
        .word("ข้าว", "kha:w", 800)
        .word("ไป", "pay", 3000)
}

#[test]
fn a_pick_after_another_word_leaves_the_word_taught_for_any_word_before() {
    let mut engine = he_enter_or_rice().engine();
    assert_eq!(first(&engine, "kao"), "เขา");
    pick(&mut engine, "kao", "ข้าว");
    pick(&mut engine, "kao", "ข้าว");
    assert_eq!(first(&engine, "kao"), "ข้าว");
    // After ไป the user wants เข้า, once.
    pick_after(&mut engine, "kao", &after("ไป"), "เข้า");
    let memory = engine.export_memory();
    assert!(memory.contains("kao\t\tข้าว\t2\t"), "{memory}");
    assert!(memory.contains("kao\tไป\tเข้า\t1\t"), "{memory}");
    assert_eq!(first(&engine, "kao"), "ข้าว");
    pick_after(&mut engine, "kao", &after("ไป"), "เข้า");
    assert_eq!(engine.convert("kao", &after("ไป")).full[0].text, "เข้า");
    assert_eq!(first(&engine, "kao"), "ข้าว");
}

#[test]
fn reporting_the_row_that_already_leads_teaches_nothing_even_without_the_first_choice() {
    let mut engine = forest_aunt_or_particle().engine();
    for latin in ["pa", "paipa", "naipa", "paipapa"] {
        let conversion = convert(&engine, latin);
        // The whole first row, and its first word alone.
        let best = conversion.full[0].clone();
        engine.learn(latin, &LeftContext::default(), &best, None);
        let mut lead = best.clone();
        lead.words.truncate(1);
        lead.text = lead.words[0].text.clone();
        lead.latin_len = lead.words[0].latin.end;
        engine.learn(latin, &LeftContext::default(), &lead, None);
    }
    assert_eq!(engine.export_memory(), "");
}

#[test]
fn a_row_picked_twice_is_first_even_when_a_rival_shares_its_new_word() {
    // อ่านไหน over อันไหน: lifting อ่าน alone also lifts อ่านใน, which then leads; the
    // second pick must still make อ่านไหน first.
    let engine = Lex::new()
        .word("อัน", "an", 3000)
        .word("อ่าน", "a:n", 300)
        .word("ไหน", "nay", 1000)
        .word("ใน", "nay", 3000)
        .pair("อัน", "ไหน", 2000)
        .pair("อ่าน", "ใน", 30)
        .engine();
    let mut engine = engine;
    assert_eq!(first(&engine, "annai"), "อันไหน");
    pick(&mut engine, "annai", "อ่านไหน");
    pick(&mut engine, "annai", "อ่านไหน");
    assert_eq!(first(&engine, "annai"), "อ่านไหน");
}

// ---- Words picked from the start of the buffer ------------------------------------------

/// `pathum` is ปทุม; ประ read from `pa` begins ประทุม, far behind. `panha` is ปัญหา, and
/// ประ นะ would read it too.
fn province_or_prefix() -> Lex {
    Lex::new()
        .word("ปทุม", "pa.thum", 400)
        .word("ประ", "pra", 60)
        .word("ป่ะ", "pa", 200)
        .word("ทุม", "thum", 1)
        .word("ปัญหา", "pan.ha:", 300)
        .word("นะ", "na", 3000)
        .word("ฮา", "ha:", 50)
}

#[test]
fn a_word_picked_from_the_start_is_lifted_only_until_it_leads_its_own_letters() {
    let mut engine = province_or_prefix().engine();
    assert_eq!(first(&engine, "pathum"), "ปทุม");
    assert_eq!(first(&engine, "pa"), "ป่ะ");
    assert_eq!(first(&engine, "panha"), "ปัญหา");
    pick(&mut engine, "pathum", "ประ");
    pick(&mut engine, "pathum", "ประ");
    // The user's choice of ประ for `pa`.
    assert_eq!(first(&engine, "pa"), "ประ");
    // No more than that: it does not take `pa` out of ปัญหา, and the lift is far from the
    // most an entry may have.
    assert_eq!(first(&engine, "panha"), "ปัญหา");
    let lift = engine.memory().lift("pa", "", "ประ");
    assert!(lift > 0.0 && lift < 8.0, "{lift}");
    // So ประทุม, which needed more, is not first for `pathum`.
    assert_eq!(first(&engine, "pathum"), "ปทุม");
}

#[test]
fn a_word_that_begins_no_reading_of_the_buffer_is_remembered_with_no_lift() {
    // `fin`: ฟรี reads `fi`, and nothing reads the `n` after it.
    let mut engine = Lex::new()
        .word("ฟิน", "fin", 300)
        .word("ฟรี", "fri:", 200)
        .word("ฟี", "fi:", 300)
        .engine();
    assert_eq!(first(&engine, "fin"), "ฟิน");
    assert_eq!(first(&engine, "fi"), "ฟี");
    pick(&mut engine, "fin", "ฟรี");
    pick(&mut engine, "fin", "ฟรี");
    assert_eq!(engine.export_memory(), "fi\t\tฟรี\t2\t0\t1\n");
    // It still says what the user chose for those letters.
    assert_eq!(first(&engine, "fi"), "ฟรี");
    assert_eq!(first(&engine, "fin"), "ฟิน");
}

/// `lokpaiprasat`: โลก ไป ประสาท leads; the user means โรค ปลาย ประสาท, and โรค ภัย is a
/// common pair.
fn nerve_disease() -> Lex {
    Lex::new()
        .word("โลก", "lo:k", 2000)
        .word("โรค", "ro:k", 400)
        .word("ไป", "pay", 3000)
        .word("ภัย", "phay", 300)
        .word("ปลาย", "pla:y", 200)
        .word("ประสาท", "pra.sa:t", 100)
        .pair("โลก", "ไป", 600)
        .pair("โรค", "ภัย", 65)
        .pair("ไป", "ประสาท", 2)
        .pair("ภัย", "ประสาท", 2)
}

/// Picks `word` from the start of `latin`, then `rest` for what is left, after `word`.
fn pick_word_by_word(engine: &mut Engine, latin: &str, word: &str, rest: &str) {
    pick(engine, latin, word);
    let left = convert(engine, latin);
    let row = (left.prefix.iter().chain(&left.full))
        .find(|row| row.text == word)
        .expect("the word is offered");
    let rest_latin = latin[row.latin_len..].to_string();
    pick_after(engine, &rest_latin, &after(word), rest);
}

#[test]
fn a_first_pick_never_puts_first_a_text_the_user_did_not_see_first_or_pick() {
    let mut engine = nerve_disease().engine();
    assert_eq!(first(&engine, "lokpaiprasat"), "โลกไปประสาท");
    pick_word_by_word(&mut engine, "lokpaiprasat", "โรค", "ปลายประสาท");
    let now = first(&engine, "lokpaiprasat");
    assert!(
        ["โลกไปประสาท", "โรคปลายประสาท"].contains(&now.as_str()),
        "{now}"
    );
    pick_word_by_word(&mut engine, "lokpaiprasat", "โรค", "ปลายประสาท");
    assert_eq!(first(&engine, "lokpaiprasat"), "โรคปลายประสาท");
}
