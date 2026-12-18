//! Tone digits: a digit typed right after a syllable is the tone it is said with. Each case
//! is on a lexicon small enough to see why, and beside the same letters without the digit.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::{Lex, after, convert, first, full, texts};
use kunchai_core::convert::{Candidate, Convert, LeftContext};
use kunchai_core::decode::Weights;
use kunchai_core::engine::Engine;
use kunchai_core::latin::table::SHARED_ACROSS_A_DIGIT;
use kunchai_core::phon::Tone;
use kunchai_core::session::{Key, Session};

fn come_dog_horse() -> Lex {
    Lex::new()
        .word("มา", "ma:0", 900)
        .word("หมา", "ma:4", 200)
        .word("ม้า", "ma:3", 100)
}

/// What the cheapest reading of `latin` as `text` costs.
fn cost(engine: &Engine, latin: &str, text: &str) -> f32 {
    engine
        .explain_text(latin, &LeftContext::default(), text)
        .unwrap_or_else(|| panic!("`{latin}` does not spell `{text}`"))
        .total
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// Commits the reading with this text as a session does: learned over the first row,
/// unless it is the first row.
fn pick(engine: &mut Engine, latin: &str, text: &str) {
    let left = LeftContext::default();
    let conversion = engine.convert(latin, &left);
    let rows = (conversion.full.iter())
        .chain(&conversion.prefix)
        .chain(&conversion.completions);
    let candidate: Candidate = (rows.clone())
        .find(|candidate| candidate.text == text)
        .unwrap_or_else(|| panic!("`{latin}` does not offer `{text}`"))
        .clone();
    let over = conversion.first().or(conversion.prefix.first()).cloned();
    if over.as_ref() != Some(&candidate) {
        engine.learn(latin, &left, &candidate, over.as_ref());
    }
}

#[test]
fn a_digit_after_a_syllable_puts_first_the_word_said_with_that_tone() {
    let engine = come_dog_horse().engine();
    assert_eq!(full(&engine, "ma"), ["มา", "หมา", "ม้า"]);
    assert_eq!(full(&engine, "ma0"), ["มา", "หมา", "ม้า"]);
    // The words said with another tone stay in the list, behind, in their own order.
    assert_eq!(full(&engine, "ma4"), ["หมา", "มา", "ม้า"]);
    assert_eq!(full(&engine, "ma3"), ["ม้า", "มา", "หมา"]);
    // Capitals and an apostrophe after the digit change nothing.
    assert_eq!(full(&engine, "MA4"), ["หมา", "มา", "ม้า"]);
    assert_eq!(full(&engine, "ma4'"), ["หมา", "มา", "ม้า"]);
    // A tone no word here is said with: all contradict it alike, and keep their order.
    assert_eq!(full(&engine, "ma1"), ["มา", "หมา", "ม้า"]);
}

#[test]
fn a_digit_that_is_not_right_after_a_letter_is_not_a_tone() {
    let engine = come_dog_horse().engine();
    for unreadable in ["4ma", "ma44", "ma'4", "ma5", "ma9", "4", "ma4 ", "m4a4"] {
        let conversion = convert(&engine, unreadable);
        if unreadable == "m4a4" {
            // Well formed, but no syllable is `m` alone.
            assert!(conversion.full.is_empty(), "{unreadable}");
            continue;
        }
        assert_eq!(conversion, Default::default(), "{unreadable:?}");
        let left = LeftContext::default();
        assert!(engine.explain(unreadable, &left).is_none(), "{unreadable}");
    }
}

#[test]
fn the_tone_cost_is_added_once_for_each_syllable_said_with_another_tone() {
    let engine = Lex::new()
        .word("อนาคต", "a1.na:0.khot3", 300)
        .word("มา", "ma:0", 900)
        .engine();
    let tone_cost = Weights::default().tone_cost;
    let plain = cost(&engine, "anakot", "อนาคต");
    // Nothing for the right tone, typed after some syllables or after all.
    for agreeing in ["a1nakot", "ana0kot", "anakot3", "a1na0kot3", "a1'na0kot3"] {
        assert!(close(cost(&engine, agreeing, "อนาคต"), plain), "{agreeing}");
    }
    // A syllable with no digit after it has no typed tone, whatever the digits elsewhere.
    for (typed, misses) in [
        ("anakot0", 1.0),
        ("a0nakot", 1.0),
        ("ana4kot", 1.0),
        ("a0na0kot3", 1.0),
        ("a0na1kot3", 2.0),
        ("a3na3kot1", 3.0),
    ] {
        let found = cost(&engine, typed, "อนาคต");
        assert!(
            close(found, plain + misses * tone_cost),
            "{typed}: {found} against {plain}"
        );
    }
    let left = LeftContext::default();
    let taken_apart = engine.explain("a0na1kot3", &left).expect("a reading");
    assert!(close(taken_apart.words[0].tone, 2.0 * tone_cost));
    let parts = &taken_apart.words[0];
    let sum = parts.count + parts.spelling + parts.penalty + parts.word + parts.tone - parts.memory;
    assert!(close(sum + taken_apart.end, taken_apart.total));
    assert_eq!(
        engine.explain("anakot", &left).expect("a reading").words[0].tone,
        0.0
    );
}

#[test]
fn the_tone_cost_is_a_weight() {
    let with = |tone_cost: f32| {
        let weights = Weights {
            tone_cost,
            ..Weights::default()
        };
        Engine::with_weights(&come_dog_horse().bytes(), weights).expect("a lexicon")
    };
    // Costing nothing, a digit changes nothing; so does a cost that is no number or below 0.
    for nothing in [0.0, f32::NAN, -3.0] {
        let engine = with(nothing);
        assert_eq!(full(&engine, "ma4"), ["มา", "หมา", "ม้า"], "{nothing}");
        assert!(close(cost(&engine, "ma4", "มา"), cost(&engine, "ma", "มา")));
    }
    // A small cost does not outweigh how much commoner มา is.
    assert_eq!(first(&with(0.5), "ma4"), "มา");
    assert_eq!(first(&with(6.0), "ma4"), "หมา");
    // Infinite: the words that contradict the digit are not offered at all.
    let strict = with(f32::INFINITY);
    assert_eq!(full(&strict, "ma4"), ["หมา"]);
    assert_eq!(full(&strict, "ma1"), Vec::<String>::new());
    assert_eq!(full(&strict, "ma"), ["มา", "หมา", "ม้า"]);
}

fn not_can() -> Lex {
    Lex::new()
        .word("ไหม", "may4", 900)
        .word("ไหม", "may3", 0)
        .word("ไม่", "may2", 800)
        .word("ใหม่", "may1", 500)
        .word("ไม้", "ma:y3", 300)
        .word("ได้", "da:y2", 900)
        .word("ใด", "day0", 400)
        .word("ดาย", "da:y0", 30)
}

#[test]
fn each_syllable_of_a_buffer_takes_its_own_digit() {
    let engine = not_can().engine();
    assert_eq!(first(&engine, "mai2dai2"), "ไม่ได้");
    assert_eq!(first(&engine, "mai1dai0"), "ใหม่ใด");
    assert_eq!(first(&engine, "mai4dai2"), "ไหมได้");
    // A digit after the first word only leaves the second as it is without digits.
    let second = |latin: &str| convert(&engine, latin).full[0].words[1].text.clone();
    assert_eq!(second("mai2dai"), second("maidai"));
    assert_eq!(
        first(&engine, "mai2dai")
            .chars()
            .take(3)
            .collect::<String>(),
        "ไม่"
    );
    // The words' ranges take their digits: nothing is left between them.
    let conversion = convert(&engine, "mai2dai2");
    let ranges: Vec<_> = (conversion.full[0].words.iter())
        .map(|word| word.latin.clone())
        .collect();
    assert_eq!(ranges, [0..4, 4..8]);
    assert_eq!(conversion.full[0].latin_len, 8);
}

#[test]
fn a_word_said_two_ways_agrees_with_either_tone() {
    let engine = not_can().engine();
    let plain = cost(&engine, "mai", "ไหม");
    assert!(close(cost(&engine, "mai4", "ไหม"), plain));
    assert!(close(cost(&engine, "mai3", "ไหม"), plain));
    assert!(cost(&engine, "mai2", "ไหม") > plain + 1.0);
    assert_eq!(first(&engine, "mai4"), "ไหม");
    // ไม้ is also said high, but ไหม is far commoner.
    assert_eq!(first(&engine, "mai3"), "ไหม");
    assert_eq!(first(&engine, "mai2"), "ไม่");
    assert_eq!(first(&engine, "mai1"), "ใหม่");
}

#[test]
fn a_one_word_row_of_the_start_takes_its_digit_with_it() {
    let engine = not_can().engine();
    let conversion = convert(&engine, "mai2dai2");
    let no = (conversion.prefix.iter())
        .find(|row| row.text == "ไม่")
        .expect("ไม่ as a row of the start");
    assert_eq!((no.latin_len, no.words[0].latin.clone()), (4, 0..4));
    // It leads the rows of the start: the best reading of the whole buffer begins with it.
    assert_eq!(conversion.prefix[0].text, "ไม่");
    // With an apostrophe after the digit, that goes too.
    let conversion = convert(&engine, "mai2'dai2");
    assert_eq!(conversion.prefix[0].latin_len, 5);
}

fn today() -> Lex {
    Lex::new()
        .word("วันนี้", "wan0.ni:3", 500)
        .word("วัน", "wan0", 800)
        .word("นี้", "ni:3", 700)
        .word("อี", "i:0", 50)
}

/// What the cheapest reading of the shared final costs more after a digit than without.
fn across_a_digit() -> f32 {
    Weights::default().spelling_weight * SHARED_ACROSS_A_DIGIT
}

#[test]
fn the_consonant_after_a_digit_can_also_close_the_syllable_the_digit_ends() {
    let engine = today().engine();
    // Without digits, the `n` is the end of one syllable and the start of the next.
    assert_eq!(first(&engine, "wanee"), "วันนี้");
    // With a digit before it, it is still: the digit is the tone of วัน, the last of นี้.
    for typed in ["wa0nee3", "wa0nee", "wanee3"] {
        assert_eq!(first(&engine, typed), "วันนี้", "{typed}");
    }
    let plain = cost(&engine, "wanee", "วันนี้");
    assert!(close(
        cost(&engine, "wa0nee3", "วันนี้"),
        plain + across_a_digit()
    ));
    assert!(close(
        cost(&engine, "wa0nee", "วันนี้"),
        plain + across_a_digit()
    ));
    // The digit before the shared final is the first syllable's, the last the second's.
    let tone_cost = Weights::default().tone_cost;
    let shared = plain + across_a_digit();
    assert!(close(cost(&engine, "wa4nee3", "วันนี้"), shared + tone_cost));
    assert!(close(cost(&engine, "wa0nee4", "วันนี้"), shared + tone_cost));
    assert!(close(
        cost(&engine, "wa1nee1", "วันนี้"),
        shared + 2.0 * tone_cost
    ));
    // Written out, the final works as before and costs no sharing.
    assert_eq!(first(&engine, "wan0nee3"), "วันนี้");
    assert!(cost(&engine, "wan0nee3", "วันนี้") < plain);
    // With a digit after it, the `n` belongs to the first syllable only.
    let split = full(&engine, "wan0ee");
    assert_eq!(split[0], "วันอี");
    assert!(split.iter().all(|text| !text.contains("นี้")), "{split:?}");
    // No vowel or first consonant spans a digit.
    assert!(full(&engine, "w0anee").is_empty());
    // An apostrophe after the digit says the syllable ends there: `wa` is no word here.
    assert!(full(&engine, "wa0'nee").is_empty());
    assert!(full(&engine, "wa'nee").is_empty());
    // A digit last: the syllable before it ends there, nothing after it to share.
    assert!(full(&engine, "wa0").is_empty());
    assert_eq!(first(&engine, "wan0"), "วัน");
    // The final with nothing after it is not shared yet, as without the digit (`wan`).
    assert!(full(&engine, "wa0n").is_empty());
}

#[test]
fn a_consonant_that_cannot_end_a_syllable_is_not_shared_across_a_digit() {
    let engine = Lex::new()
        .word("หมา", "ma:4", 200)
        .word("ไห", "hay4", 50)
        .word("ยาย", "ya:y0", 300)
        .word("หมาย", "ma:y4", 900)
        .word("ไหม", "may4", 900)
        .engine();
    // `h` and `y` spell no final consonant to share: the letters after the digit are the
    // next syllable alone.
    assert_eq!(full(&engine, "ma4hai4"), ["หมาไห"]);
    assert_eq!(full(&engine, "ma4yai0"), ["หมายาย"]);
    // The glide `y` ends หมาย without a digit, and with one after it.
    assert_eq!(first(&engine, "mai4"), "ไหม");
    assert_eq!(first(&engine, "maay4"), "หมาย");
}

#[test]
fn two_syllables_in_a_row_may_each_share_the_consonant_after_their_digit() {
    let engine = Lex::new()
        .word("สวัสดี", "sa1.wat1.di:0", 400)
        .word("สับปะรด", "sap1.pa1.rot3", 200)
        .word("สวะ", "sa1.wa1", 30)
        .word("ดี", "di:0", 900)
        .word("ปะ", "pa1", 40)
        .word("รถ", "rot3", 600)
        .engine();
    for (plain, toned) in [("sawadee", "sa1wa1dee0"), ("saparot", "sa1pa1rot3")] {
        let want = first(&engine, plain);
        assert_eq!(first(&engine, toned), want, "{toned}");
        assert!(close(
            cost(&engine, toned, &want),
            cost(&engine, plain, &want) + across_a_digit()
        ));
    }
    // สับ shares its `p` after the digit and ปะ nothing: one sharing is paid.
    assert_eq!(first(&engine, "sa1pa1rot3"), "สับปะรด");
    // Two in a row in one buffer: วัน and นัก each close with the letter after their digit.
    let engine = Lex::new()
        .word("วัน", "wan0", 800)
        .word("นักกีฬา", "nak3.ki:0.la:0", 300)
        .engine();
    let taken_apart = engine
        .explain("wa0na3kee0la0", &LeftContext::default())
        .expect("a reading");
    assert_eq!(taken_apart.text, "วันนักกีฬา");
    assert!(taken_apart.words.iter().all(|word| word.tone == 0.0));
}

#[test]
fn an_explanation_says_where_each_syllable_ends_and_its_tone() {
    let engine = Lex::new()
        .word("อนาคต", "a1.na:0.khot3", 300)
        .word("วันนี้", "wan0.ni:3", 500)
        .engine();
    let left = LeftContext::default();
    let future = engine.explain("anakot", &left).expect("a reading");
    let word = &future.words[0];
    assert_eq!(word.tones, [Tone::Low, Tone::Mid, Tone::High]);
    assert_eq!(word.syllable_ends, [1, 3, 6]);
    assert!(!word.shares_consonant);
    // Apostrophes come after the place of the digit.
    let future = engine.explain("a'na'kot", &left).expect("a reading");
    assert_eq!(future.words[0].syllable_ends, [1, 4, 8]);
    let today = engine.explain("wanee", &left).expect("a reading");
    assert!(today.words[0].shares_consonant);
    // The digit of a syllable that shares its final goes before that consonant, where it is
    // typed (`wa0nee3`).
    assert_eq!(today.words[0].syllable_ends, [2, 5]);
    let toned = engine.explain("wa0nee3", &left).expect("a reading");
    assert_eq!(toned.text, "วันนี้");
    assert!(toned.words[0].shares_consonant);
    assert_eq!(toned.words[0].syllable_ends, [2, 6]);
    assert_eq!(toned.words[0].latin, 0..7);
    let today = engine.explain("wannee", &left).expect("a reading");
    assert!(!today.words[0].shares_consonant);
    assert_eq!(today.words[0].syllable_ends, [3, 6]);
}

#[test]
fn memory_is_kept_under_the_letters_and_helps_only_words_that_agree() {
    let mut engine = come_dog_horse().engine();
    pick(&mut engine, "ma", "ม้า");
    pick(&mut engine, "ma", "ม้า");
    assert_eq!(first(&engine, "ma"), "ม้า");
    // The entry is under the letters, so it holds when the right tone is typed too.
    assert_eq!(first(&engine, "ma3"), "ม้า");
    // Typed with another tone, ม้า is neither lifted nor the favourite: the list is the one
    // an engine that learned nothing gives.
    let fresh = come_dog_horse().engine();
    for other in ["ma0", "ma4", "ma1"] {
        assert_eq!(convert(&engine, other), convert(&fresh, other), "{other}");
    }
    assert_eq!(first(&engine, "ma4"), "หมา");
    assert_eq!(first(&engine, "ma0"), "มา");
}

#[test]
fn a_pick_at_a_buffer_with_digits_is_remembered_under_its_letters() {
    let mut engine = Lex::new()
        .word("เข้า", "khaw2", 900)
        .word("ข้าว", "kha:w2", 400)
        .word("เขา", "khaw4", 950)
        .engine();
    assert_eq!(full(&engine, "kao2"), ["เข้า", "ข้าว", "เขา"]);
    pick(&mut engine, "kao2", "ข้าว");
    pick(&mut engine, "kao2", "ข้าว");
    assert_eq!(first(&engine, "kao2"), "ข้าว");
    let memory = engine.export_memory();
    let entries: Vec<Vec<&str>> = (memory.lines())
        .map(|line| line.split('\t').take(3).collect())
        .collect();
    assert_eq!(entries, [["kao", "", "ข้าว"]]);
    // The same entry serves the letters alone, and no other tone.
    assert_eq!(first(&engine, "kao"), "ข้าว");
    assert_eq!(first(&engine, "kao4"), "เขา");
    // A file written before tones were typed loads as it did.
    let mut again = Lex::new()
        .word("เข้า", "khaw2", 900)
        .word("ข้าว", "kha:w2", 400)
        .word("เขา", "khaw4", 950)
        .engine();
    again.import_memory(&memory);
    assert_eq!(again.export_memory(), memory);
    assert_eq!(first(&again, "kao2"), "ข้าว");
}

#[test]
fn a_row_that_contradicts_a_typed_tone_teaches_nothing() {
    let mut engine = come_dog_horse().engine();
    // The user typed the rising tone and then took มา: the digit or the pick was a slip.
    pick(&mut engine, "ma4", "มา");
    pick(&mut engine, "ma4", "มา");
    assert_eq!(engine.export_memory(), "");
    assert_eq!(full(&engine, "ma4"), ["หมา", "มา", "ม้า"]);
    // In a row of several words, one contradicting word is enough.
    let mut engine = not_can().engine();
    let conversion = convert(&engine, "mai2dai0");
    let slip = (conversion.full.iter())
        .find(|row| row.text == "ไม่ได้")
        .expect("ไม่ได้ is still offered")
        .clone();
    assert_ne!(conversion.full[0], slip);
    let left = LeftContext::default();
    engine.learn("mai2dai0", &left, &slip, conversion.full.first());
    assert_eq!(engine.export_memory(), "");
    // A row that agrees is learned as ever.
    let mut engine = come_dog_horse().engine();
    pick(&mut engine, "ma", "หมา");
    assert_ne!(engine.export_memory(), "");
}

fn fried_rice() -> Lex {
    Lex::new()
        .word("ข้าวผัด", "kha:w2.phat1", 300)
        .word("ขาวผ่าน", "kha:w4.pha:n1", 200)
        .word("ข้าว", "kha:w2", 400)
        .word("ขาว", "kha:w4", 500)
        .word("ผัด", "phat1", 50)
        .word("ป่า", "pa:1", 600)
}

#[test]
fn a_completion_obeys_the_tones_of_the_syllables_typed_in_full() {
    let engine = fried_rice().engine();
    let completed = |latin: &str| texts(&convert(&engine, latin).completions);
    assert_eq!(completed("kaop"), ["ข้าวผัด", "ขาวผ่าน"]);
    assert_eq!(completed("kao2p"), ["ข้าวผัด", "ขาวผ่าน"]);
    assert_eq!(completed("kao4p"), ["ขาวผ่าน", "ข้าวผัด"]);
    // Nothing begun after the digit: the next syllable is any at all.
    assert_eq!(completed("kao4"), ["ขาวผ่าน", "ข้าวผัด"]);
    // The begun part holds no digit: `p1` is a syllable typed in full, and it is none.
    assert!(completed("kao2p1").is_empty());
    assert!(completed("kao2pa1").is_empty());
    // The contradicting completion costs the tone cost more than it does without digits.
    let costs = |latin: &str, text: &str| {
        let conversion = convert(&engine, latin);
        let row = conversion.completions.iter().find(|row| row.text == text);
        row.unwrap_or_else(|| panic!("{latin} completes no {text}"))
            .cost
    };
    let tone_cost = Weights::default().tone_cost;
    assert!(close(costs("kao2p", "ข้าวผัด"), costs("kaop", "ข้าวผัด")));
    assert!(close(
        costs("kao4p", "ข้าวผัด"),
        costs("kaop", "ข้าวผัด") + tone_cost
    ));
    // A completion uses the whole buffer, its digits too.
    let conversion = convert(&engine, "kao2p");
    assert_eq!(conversion.completions[0].latin_len, 5);
    assert_eq!(conversion.completions[0].words[0].latin, 0..5);
}

#[test]
fn a_completion_picked_twice_goes_first_only_where_it_agrees() {
    let mut engine = fried_rice().engine();
    assert!(!convert(&engine, "kaopa").full.is_empty());
    pick(&mut engine, "kaopa", "ขาวผ่าน");
    pick(&mut engine, "kaopa", "ขาวผ่าน");
    let conversion = convert(&engine, "kaopa");
    assert!(conversion.completion_first);
    assert_eq!(conversion.completions[0].text, "ขาวผ่าน");
    // With the tone it is said with, the same.
    let conversion = convert(&engine, "kao4pa");
    assert!(conversion.completion_first);
    assert_eq!(conversion.completions[0].text, "ขาวผ่าน");
    // With another tone, the memory does nothing: an engine that learned nothing agrees.
    let fresh = fried_rice().engine();
    assert_eq!(convert(&engine, "kao2pa"), convert(&fresh, "kao2pa"));
    assert!(!convert(&engine, "kao2pa").completion_first);
}

#[test]
fn a_tone_typed_after_a_word_holds_after_the_word_before_too() {
    let engine = (come_dog_horse().word("ขี่", "khi:1", 300))
        .pair("ขี่", "ม้า", 200)
        .engine();
    // After ขี่ the horse leads; a typed tone still overrides the pair.
    assert_eq!(first(&engine, "keema"), "ขี่ม้า");
    assert_eq!(first(&engine, "keema4"), "ขี่หมา");
    assert_eq!(first(&engine, "kee1ma3"), "ขี่ม้า");
    let conversion = engine.convert("ma4", &after("ขี่"));
    assert_eq!(conversion.full[0].text, "หมา");
}

#[test]
fn a_buffer_of_the_longest_length_may_hold_digits() {
    let engine = come_dog_horse().engine();
    // 21 words of three bytes and one letter over: 64 bytes, and the last `m` reads nothing.
    let long = "ma4".repeat(21);
    assert_eq!(first(&engine, &long), "หมา".repeat(21));
    assert_eq!(long.len(), 63);
    let full_length = format!("{long}4");
    assert_eq!(convert(&engine, &full_length), Default::default());
    let too_long = "ma4".repeat(22);
    assert_eq!(convert(&engine, &too_long), Default::default());
}

fn yesterday_today() -> Lex {
    today()
        .word("วา", "wa:0", 300)
        .word("วาน", "wa:n0", 200)
        .word("หนี", "ni:4", 100)
}

#[test]
fn a_word_that_shares_its_final_across_a_digit_is_no_row_of_the_start() {
    let engine = yesterday_today().engine();
    let conversion = convert(&engine, "wa0nee3");
    // In a reading of the whole buffer the words' ranges overlap on the shared letter, as
    // without the digit; the first takes the digit before it.
    let words: Vec<_> = (conversion.full.iter())
        .find(|row| row.words.len() == 2 && row.words[0].text == "วาน")
        .expect("วานนี้ in two words")
        .words
        .iter()
        .map(|word| word.latin.clone())
        .collect();
    assert_eq!(words, [0..4, 3..7]);
    // Alone, a word that ends in the shared final is not offered: the digit ends its
    // syllable before the `n`. The rows of the start end at the digit, as before finals were
    // shared across one, and leave the rest from the letter after it.
    let starts = texts(&conversion.prefix);
    for text in ["วัน", "วาน"] {
        assert!(
            starts.iter().all(|start| start != text),
            "{text} in {starts:?}"
        );
    }
    let row = (conversion.prefix.iter())
        .find(|row| row.text == "วา")
        .expect("วา is a row of the start");
    assert_eq!((row.latin_len, row.words[0].latin.clone()), (3, 0..3));
    assert!(conversion.prefix.iter().all(|row| row.latin_len == 3));
    // Without the digit the shared final may end a row of the start, as before.
    let plain = convert(&engine, "wanee");
    let row = (plain.prefix.iter()).find(|row| row.text == "วาน");
    assert_eq!(row.map(|row| row.latin_len), Some(2));
    // With no reading of the whole buffer, neither: `wa0npai` leaves `npai`, which reads
    // nothing, and วาน would leave the `n` it uses.
    let stuck = convert(&engine, "wa0npai");
    assert!(stuck.full.is_empty());
    assert!(
        texts(&stuck.prefix).iter().all(|start| start != "วาน"),
        "{:?}",
        stuck.prefix
    );

    // In a session: committing วา leaves `nee3`, read with วา before it.
    let mut engine = yesterday_today().engine();
    let mut session = Session::new();
    for c in "wa0nee3".chars() {
        session.handle_key(Key::Char(c), &mut engine);
    }
    let rows = &session.view().rows;
    assert!(
        rows.iter().all(|row| row.text != "วัน" && row.text != "วาน"),
        "{rows:?}"
    );
    let at = (rows.iter())
        .position(|row| row.text == "วา")
        .unwrap_or_else(|| panic!("วา is not on the first page: {rows:?}"));
    session.handle_key(Key::Down, &mut engine);
    let committed = session.handle_key(Key::Char(char::from(b'1' + at as u8)), &mut engine);
    assert_eq!(committed.commit.as_deref(), Some("วา"));
    assert_eq!(session.view().preedit, "nee3");
    assert_eq!(session.view().rows[0].text, "นี้");
}

#[test]
fn a_pick_across_a_digit_is_remembered_as_the_same_pick_with_the_final_written_before_it() {
    let picked = |latin: &str| {
        let mut engine = yesterday_today().engine();
        pick(&mut engine, latin, "วานนี้");
        pick(&mut engine, latin, "วานนี้");
        engine
    };
    let toned = picked("wa0nee3");
    let written = picked("wan0nee3");
    let plain = picked("wanee");
    // The same entries: the letters, the word before and the word. How much each lifts
    // depends on how far behind the pick was, which the digits change.
    let entries = |engine: &Engine| -> Vec<String> {
        (engine.export_memory().lines())
            .map(|line| line.split('\t').take(3).collect::<Vec<_>>().join(" "))
            .collect()
    };
    assert_eq!(entries(&toned), ["nee วาน นี้", "wan  วาน"]);
    assert_eq!(entries(&toned), entries(&written));
    assert_eq!(entries(&toned), entries(&plain));
    // The first word is lifted at most until it leads the one-word readings of its own
    // letters, which across the digit are the same letters typed alone (`wan0`): it is
    // lifted as far as with the final written before the digit, not left at nothing. Here
    // the tone settles nothing among those readings, so that is also as far as without it.
    let lift = |engine: &Engine| -> u32 {
        (engine.export_memory().lines())
            .find(|line| line.starts_with("wan\t"))
            .and_then(|line| line.split('\t').nth(4))
            .and_then(|lift| lift.parse().ok())
            .expect("an entry for wan")
    };
    assert!(lift(&plain) > 0);
    assert_eq!(lift(&toned), lift(&written));
    assert_eq!(lift(&toned), lift(&plain));
    // All now lead with it, with the digits and without.
    for engine in [&toned, &written, &plain] {
        assert_eq!(first(engine, "wanee"), "วานนี้");
        assert_eq!(first(engine, "wa0nee3"), "วานนี้");
    }
}

#[test]
fn a_pick_across_a_digit_is_bounded_by_its_first_word_typed_alone_with_the_digit() {
    // `kan` reads ก้าน first, `kan0` กัน: the tone settles which word leads those letters.
    let lex = || {
        Lex::new()
            .word("ก้าน", "ka:n3", 900)
            .word("กัน", "kan0", 300)
            .word("กา", "ka:0", 800)
            .word("นะ", "na3", 700)
    };
    assert_eq!(full(&lex().engine(), "kan")[0], "ก้าน");
    assert_eq!(full(&lex().engine(), "kan0")[0], "กัน");
    let lift = |latin: &str| -> u32 {
        let mut engine = lex().engine();
        assert_ne!(first(&engine, latin), "กันนะ", "{latin}");
        pick(&mut engine, latin, "กันนะ");
        (engine.export_memory().lines())
            .find(|line| line.starts_with("kan\t"))
            .and_then(|line| line.split('\t').nth(4))
            .and_then(|lift| lift.parse().ok())
            .expect("an entry for kan")
    };
    // กัน already leads `kan0`, the letters it is typed with alone across the digit, so the
    // pick at `ka0na3` lifts it by nothing; the same pick at `kana` must lift it past ก้าน.
    assert_eq!(lift("ka0na3"), 0);
    assert!(lift("kana") > 0);
}

#[test]
fn a_buffer_of_the_longest_length_may_share_finals_across_its_digits() {
    let engine = today().engine();
    let long = "wa0nee3".repeat(9);
    assert_eq!(long.len(), 63);
    assert_eq!(first(&engine, &long), "วันนี้".repeat(9));
    let full_length = format!("{long}w");
    assert_eq!(full_length.len(), 64);
    assert!(kunchai_core::latin::Buffer::parse(&full_length).is_some());
    assert_eq!(
        convert(&engine, &format!("{full_length}a")),
        Default::default()
    );
}

#[test]
fn a_completion_reads_a_final_shared_across_a_digit() {
    let engine = Lex::new()
        .word("วันนี้", "wan0.ni:3", 500)
        .word("วันเกิด", "wan0.koet1", 300)
        .word("วา", "wa:0", 300)
        .engine();
    // `wa0ne`: วัน closes with the `n` after the digit, and `ne` begins นี้.
    let conversion = convert(&engine, "wa0ne");
    let rows: Vec<&str> = (conversion.full.iter())
        .chain(&conversion.completions)
        .map(|row| row.text.as_str())
        .collect();
    assert!(rows.contains(&"วันนี้"), "{rows:?}");
    // `wa0n`: nothing after the `n` yet to share it with, as `wan` alone shares nothing.
    let conversion = convert(&engine, "wa0n");
    assert!(
        texts(&conversion.completions)
            .iter()
            .all(|text| !text.starts_with("วัน"))
    );
    // The begun part after the shared final holds no digit.
    assert!(texts(&convert(&engine, "wa0nee3k").completions).is_empty());
}
