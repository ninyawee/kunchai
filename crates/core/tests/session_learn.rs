//! What the session teaches a real engine: only the rows the user chose over the first.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::Lex;
use kunchai_core::convert::Convert;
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
        assert_eq!(
            type_and(&mut session, &mut engine, "pa", Key::Char(digit)),
            "ป่ะ"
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
