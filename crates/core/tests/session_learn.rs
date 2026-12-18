//! What the session teaches a real engine: only the rows the user chose over the first.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::Lex;
use kunchai_core::convert::{Convert, LeftContext};
use kunchai_core::session::{Key, Session};

fn forest_aunt_or_particle() -> Lex {
    Lex::new()
        .word("ป่า", "pa:", 800)
        .word("ป้า", "pa:", 150)
        .word("ป่ะ", "pa", 20)
        .word("ไป", "pay", 3000)
}

/// Types `latin` and presses `key`, returning what was committed.
fn type_and(session: &mut Session, engine: &mut dyn Convert, latin: &str, key: Key) -> String {
    for c in latin.chars() {
        session.handle_key(Key::Char(c), engine);
    }
    session
        .handle_key(key, engine)
        .commit
        .expect("the key commits")
}

/// Picks a row of the first page by its digit, as a user does: Down moves the highlight,
/// and from then on a digit commits its row.
fn pick_row(session: &mut Session, engine: &mut dyn Convert, digit: char) -> Option<String> {
    session.handle_key(Key::Down, engine);
    session.handle_key(Key::Char(digit), engine).commit
}

fn first_row(session: &mut Session, engine: &mut dyn Convert, latin: &str) -> String {
    for c in latin.chars() {
        session.handle_key(Key::Char(c), engine);
    }
    let first = session.view().rows[0].text.clone();
    session.handle_key(Key::Escape, engine);
    first
}

/// learn-2: the spec's promise, that a word picked twice is first, holds however often the
/// usual word was accepted before.
#[test]
fn a_word_picked_twice_is_first_even_after_the_usual_word_was_accepted_many_times() {
    let mut engine = forest_aunt_or_particle().engine();
    let mut session = Session::new();
    for _ in 0..10 {
        assert_eq!(type_and(&mut session, &mut engine, "pa", Key::Space), "ป่า");
        session.reset();
    }
    assert_eq!(
        engine.export_memory(),
        "",
        "accepting the first row is not a pick"
    );
    let row = |session: &mut Session, engine: &mut dyn Convert| {
        for c in "pa".chars() {
            session.handle_key(Key::Char(c), engine);
        }
        let at = session.view().rows.iter().position(|r| r.text == "ป่ะ");
        session.handle_key(Key::Escape, engine);
        at.expect("ป่ะ is on the first page")
    };
    for _ in 0..2 {
        let at = row(&mut session, &mut engine);
        let digit = char::from(b'1' + at as u8);
        for c in "pa".chars() {
            session.handle_key(Key::Char(c), &mut engine);
        }
        assert_eq!(
            pick_row(&mut session, &mut engine, digit).as_deref(),
            Some("ป่ะ")
        );
        session.reset();
    }
    assert_eq!(first_row(&mut session, &mut engine, "pa"), "ป่ะ");
}

/// learn-1: accepting the first row in one context does not change the first row in another.
#[test]
fn accepting_the_first_row_changes_no_ranking() {
    let mut engine = forest_aunt_or_particle().engine();
    let mut session = Session::new();
    let before = engine.convert("paipa", &Default::default());
    for _ in 0..5 {
        type_and(&mut session, &mut engine, "pa", Key::Space);
        type_and(&mut session, &mut engine, "pai", Key::Enter);
        type_and(&mut session, &mut engine, "paipa", Key::Char(','));
    }
    assert_eq!(engine.convert("paipa", &Default::default()), before);
    assert_eq!(engine.export_memory(), "");
}

// ---- Changes of mind, and the word before -----------------------------------------------

/// The left context after committing `word`.
fn after(word: &str) -> LeftContext {
    LeftContext {
        last_word: Some(word.to_string()),
        at_start: false,
    }
}

/// Starts afresh and, with `prev`, types it and accepts its first row, which must be
/// `prev_word`: the next buffer then follows that word.
fn start_after(session: &mut Session, engine: &mut dyn Convert, prev: Option<(&str, &str)>) {
    session.reset();
    if let Some((latin, word)) = prev {
        assert_eq!(type_and(session, engine, latin, Key::Space), word);
        assert_eq!(session.left_context(), &after(word));
    }
}

/// Picks `text` for `latin` after `prev`, by its digit, until it is the first row. Returns
/// how many picks that took: 0 when it was first already.
fn picks_until_first(
    session: &mut Session,
    engine: &mut dyn Convert,
    prev: Option<(&str, &str)>,
    latin: &str,
    text: &str,
) -> usize {
    for picks in 0..=3 {
        start_after(session, engine, prev);
        for c in latin.chars() {
            session.handle_key(Key::Char(c), engine);
        }
        let rows = session.view().rows;
        if rows[0].text == text {
            session.handle_key(Key::Escape, engine);
            return picks;
        }
        let at = rows
            .iter()
            .position(|row| row.text == text)
            .unwrap_or_else(|| panic!("{text} is not on the first page of `{latin}`"));
        let digit = char::from(b'1' + at as u8);
        assert_eq!(pick_row(session, engine, digit).as_deref(), Some(text));
    }
    panic!("{text} is not first for `{latin}` after three picks");
}

/// learn-4: the spec's "at most two picks" holds each time the user changes their mind, with
/// no word before and after a word, and an accepted choice stays where it is.
#[test]
fn a_change_of_mind_takes_at_most_two_picks_each_way() {
    for prev in [None, Some(("pai", "ไป"))] {
        let mut engine = forest_aunt_or_particle().engine();
        let mut session = Session::new();
        start_after(&mut session, &mut engine, prev);
        assert_eq!(first_row(&mut session, &mut engine, "pa"), "ป่า");
        // To the particle, to the aunt, back to the particle, back to the engine's own
        // first choice, and away from it again.
        for (round, word) in ["ป่ะ", "ป้า", "ป่ะ", "ป่า", "ป้า"].into_iter().enumerate()
        {
            let picks = picks_until_first(&mut session, &mut engine, prev, "pa", word);
            assert!(
                (1..=2).contains(&picks),
                "change {round} after {prev:?}: {word} took {picks} picks"
            );
            // Accepting it from now on teaches nothing and moves nothing.
            let memory = engine.export_memory();
            for _ in 0..3 {
                start_after(&mut session, &mut engine, prev);
                assert_eq!(type_and(&mut session, &mut engine, "pa", Key::Space), word);
            }
            assert_eq!(engine.export_memory(), memory);
        }
    }
}

/// The session tells the engine the word the buffer followed, as it was before the commit:
/// a pick after a word is kept for that word and changes nothing anywhere else.
#[test]
fn a_pick_after_a_word_is_kept_for_that_word_only() {
    let mut engine = forest_aunt_or_particle().word("กิน", "kin", 2000).engine();
    let mut session = Session::new();
    let alone = engine.convert("pa", &LeftContext::default());
    let after_eat = engine.convert("pa", &after("กิน"));

    let go = Some(("pai", "ไป"));
    let picks = picks_until_first(&mut session, &mut engine, go, "pa", "ป่ะ");
    assert!((1..=2).contains(&picks), "{picks} picks");
    let memory = engine.export_memory();
    assert_eq!(memory.lines().count(), 1, "{memory}");
    assert!(memory.starts_with("pa\tไป\tป่ะ\t"), "{memory}");

    // With no word before, and after another word, `pa` is what it was.
    assert_eq!(engine.convert("pa", &LeftContext::default()), alone);
    assert_eq!(engine.convert("pa", &after("กิน")), after_eat);
    start_after(&mut session, &mut engine, None);
    assert_eq!(first_row(&mut session, &mut engine, "pa"), "ป่า");
    start_after(&mut session, &mut engine, Some(("kin", "กิน")));
    assert_eq!(first_row(&mut session, &mut engine, "pa"), "ป่า");

    // A pick with no word before is its own entry and leaves the one after ไป alone.
    let picks = picks_until_first(&mut session, &mut engine, None, "pa", "ป้า");
    assert!((1..=2).contains(&picks), "{picks} picks");
    let memory = engine.export_memory();
    assert!(memory.contains("pa\t\tป้า\t"), "{memory}");
    assert!(memory.contains("pa\tไป\tป่ะ\t"), "{memory}");
}

/// A buffer committed word by word with digits: each rest is converted after the word just
/// committed, and what is picked there is remembered after that word.
#[test]
fn committing_word_by_word_teaches_each_word_after_the_one_before() {
    let mut engine = forest_aunt_or_particle().engine();
    let mut session = Session::new();
    assert_eq!(first_row(&mut session, &mut engine, "paipa"), "ไปป่า");
    let digit_of = |session: &Session, text: &str| {
        let rows = session.view().rows;
        let at = rows.iter().position(|row| row.text == text);
        char::from(b'1' + at.unwrap_or_else(|| panic!("{text} is not in {rows:?}")) as u8)
    };
    for _ in 0..2 {
        session.reset();
        for c in "paipa".chars() {
            session.handle_key(Key::Char(c), &mut engine);
        }
        // The first word alone: it begins the first row, so it teaches nothing.
        let memory = engine.export_memory();
        let digit = digit_of(&session, "ไป");
        let commit = pick_row(&mut session, &mut engine, digit);
        assert_eq!(commit.as_deref(), Some("ไป"));
        assert_eq!(engine.export_memory(), memory);
        assert_eq!(session.view().preedit, "pa");
        assert_eq!(session.left_context(), &after("ไป"));
        // The rest, after ไป.
        let digit = digit_of(&session, "ป่ะ");
        let commit = pick_row(&mut session, &mut engine, digit);
        assert_eq!(commit.as_deref(), Some("ป่ะ"));
        assert!(!session.is_composing());
    }
    let memory = engine.export_memory();
    assert_eq!(memory.lines().count(), 1, "{memory}");
    assert!(memory.starts_with("pa\tไป\tป่ะ\t"), "{memory}");
    session.reset();
    assert_eq!(first_row(&mut session, &mut engine, "paipa"), "ไปป่ะ");
    assert_eq!(first_row(&mut session, &mut engine, "pa"), "ป่า");
    // Committing the taught reading word by word again changes nothing.
    for c in "paipa".chars() {
        session.handle_key(Key::Char(c), &mut engine);
    }
    let digit = digit_of(&session, "ไป");
    pick_row(&mut session, &mut engine, digit);
    assert_eq!(session.view().rows[0].text, "ป่ะ");
    session.handle_key(Key::Space, &mut engine);
    assert_eq!(engine.export_memory(), memory);
}

/// A phrase corrected one word at a time comes first within two rounds, also where a word
/// picked after the one before already leads its own letters but not the rest of the buffer:
/// here ไป after พ่อ, which ภายใน, one word over `painai`, beats as ไป ไหน.
#[test]
fn a_phrase_corrected_one_word_at_a_time_is_first_within_two_rounds() {
    let mut engine = Lex::new()
        .word("พ่อ", "pho:", 300)
        .word("พอ", "pho:", 2000)
        .word("ไป", "pay", 3000)
        .word("ภายใน", "pha:y.nay", 3000)
        .word("ไหน", "nay", 300)
        .word("ใน", "nay", 3000)
        .engine();
    let mut session = Session::new();
    let pick = |session: &mut Session, engine: &mut dyn Convert, text: &str| {
        let rows = session.view().rows;
        let at = (rows.iter().position(|row| row.text == text))
            .unwrap_or_else(|| panic!("{text} is not in {rows:?}"));
        let commit = pick_row(session, engine, char::from(b'1' + at as u8));
        assert_eq!(commit.as_deref(), Some(text));
    };
    let before = first_row(&mut session, &mut engine, "popainai");
    assert_ne!(before, "พ่อไปไหน");
    let mut firsts = Vec::new();
    for _ in 0..2 {
        session.reset();
        for c in "popainai".chars() {
            session.handle_key(Key::Char(c), &mut engine);
        }
        pick(&mut session, &mut engine, "พ่อ");
        assert_eq!(session.left_context(), &after("พ่อ"));
        if session.view().rows[0].text != "ไป" {
            pick(&mut session, &mut engine, "ไป");
        } else {
            session.handle_key(Key::Space, &mut engine);
        }
        let rows = session.view().rows;
        if rows[0].text == "ไหน" {
            session.handle_key(Key::Space, &mut engine);
        } else {
            pick(&mut session, &mut engine, "ไหน");
        }
        assert!(!session.is_composing());
        session.reset();
        firsts.push(first_row(&mut session, &mut engine, "popainai"));
    }
    assert_eq!(
        firsts.last().map(String::as_str),
        Some("พ่อไปไหน"),
        "first rows after each round: {firsts:?}; memory:\n{}",
        engine.export_memory()
    );
}
