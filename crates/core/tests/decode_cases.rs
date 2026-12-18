//! What the decoder must get right, each on a lexicon small enough to see why. Every case
//! has a neighbour that must not win, or the same input on a lexicon without the deciding
//! fact, so that a pass means the answer won for its reason.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::{Lex, after, at_start, convert, first, full, texts};
use kunchai_core::convert::{Convert, LeftContext};
use kunchai_core::decode::{FULL_LIMIT, PREFIX_LIMIT, Weights};
use kunchai_core::engine::Engine;
use kunchai_core::latin::table::SHARED_CONSONANT;

#[test]
fn bare_k_reads_as_either_sound_and_the_commoner_word_is_first() {
    let engine = Lex::new()
        .word("คน", "khon", 900)
        .word("ก้น", "kon", 50)
        .engine();
    assert_eq!(full(&engine, "kon"), ["คน", "ก้น"]);
    // `kh` is the aspirated sound only and `g` the unaspirated only, whatever the counts.
    assert_eq!(full(&engine, "khon"), ["คน"]);
    assert_eq!(full(&engine, "gon"), ["ก้น"]);
}

fn who_eats_eggs() -> Lex {
    Lex::new()
        .word("ใคร", "khray", 500)
        .word("กิน", "kin", 800)
        .word("ไข่", "khay", 200)
        .word("ไก่", "kay", 300)
}

#[test]
fn two_words_with_one_spelling_are_told_apart_by_the_compound_they_make() {
    let engine = who_eats_eggs().word("ไข่ไก่", "khay.kay", 20).engine();
    assert_eq!(first(&engine, "kraikinkaikai"), "ใครกินไข่ไก่");
    // Without the compound the commoner `kai` is read twice.
    let engine = who_eats_eggs().engine();
    assert_eq!(first(&engine, "kraikinkaikai"), "ใครกินไก่ไก่");
}

#[test]
fn two_words_with_one_spelling_are_told_apart_by_the_pairs_they_were_seen_in() {
    let engine = who_eats_eggs()
        .pair("กิน", "ไข่", 60)
        .pair("ไข่", "ไก่", 40)
        .engine();
    let conversion = convert(&engine, "kraikinkaikai");
    assert_eq!(conversion.full[0].text, "ใครกินไข่ไก่");
    let words: Vec<(&str, std::ops::Range<usize>)> = conversion.full[0]
        .words
        .iter()
        .map(|word| (word.text.as_str(), word.latin.clone()))
        .collect();
    assert_eq!(
        words,
        [("ใคร", 0..4), ("กิน", 4..7), ("ไข่", 7..10), ("ไก่", 10..13)]
    );
    assert_eq!(conversion.full[0].latin_len, 13);
    // The pairs say nothing about the other order.
    assert_ne!(conversion.full[0].text, "ใครกินไก่ไข่");
}

fn nerve_disease() -> Lex {
    Lex::new()
        .word("โรค", "ro:k", 300)
        .word("โลก", "lo:k", 600)
        .word("ปลาย", "pla:y", 100)
        .word("ไป", "pay", 3000)
        .word("ประสาท", "pra.sa:t", 80)
}

#[test]
fn l_for_r_and_a_dropped_cluster_cost_little_enough_for_a_long_word_to_win() {
    let engine = nerve_disease()
        .word("โรคปลายประสาท", "ro:k.pla:y.pra.sa:t", 2)
        .engine();
    assert_eq!(first(&engine, "lokpaiprasat"), "โรคปลายประสาท");
    // The same letters without the long word in the lexicon: the words as spelled.
    let engine = nerve_disease().engine();
    assert_eq!(first(&engine, "lokpaiprasat"), "โลกไปประสาท");
}

#[test]
fn a_typed_l_prefers_l_and_a_typed_r_prefers_r() {
    // Two words equally common, so that only the letter can order them.
    let engine = Lex::new()
        .word("โรค", "ro:k", 300)
        .word("โลก", "lo:k", 300)
        .engine();
    assert_eq!(full(&engine, "rok"), ["โรค", "โลก"]);
    assert_eq!(full(&engine, "lok"), ["โลก", "โรค"]);
}

#[test]
fn a_dropped_cluster_consonant_loses_to_the_word_as_spelled() {
    let engine = Lex::new()
        .word("ปลา", "pla:", 300)
        .word("ป้า", "pa:", 300)
        .engine();
    assert_eq!(full(&engine, "pa"), ["ป้า", "ปลา"]);
    assert_eq!(full(&engine, "pla"), ["ปลา"]);
}

fn come_here_a_bit() -> Lex {
    Lex::new()
        .word("หน่อย", "nooy", 400)
        .word("ดี", "di:", 850)
        .word("ดิ", "di", 40)
        .pair("หน่อย", "ดี", 52)
        .pair("หน่อย", "ดิ", 30)
}

#[test]
fn a_single_vowel_letter_picks_the_short_word_against_the_counts() {
    // ดี is the commoner word and the commoner pair; only the spelling speaks for ดิ.
    let engine = come_here_a_bit().engine();
    assert_eq!(first(&engine, "noydi"), "หน่อยดิ");
    assert_eq!(first(&engine, "noydee"), "หน่อยดี");
    // With spelling costs switched off, the counts decide and ดี wins both.
    let no_spelling = Weights {
        spelling_weight: 0.0,
        ..Weights::default()
    };
    let engine = Engine::with_weights(&come_here_a_bit().bytes(), no_spelling).expect("lexicon");
    assert_eq!(first(&engine, "noydi"), "หน่อยดี");
}

#[test]
fn vowel_length_is_only_a_preference() {
    // A word twenty times commoner wins over the short one even when typed with one letter.
    let engine = come_here_a_bit().engine();
    assert_eq!(full(&engine, "di"), ["ดี", "ดิ"]);
    assert_eq!(full(&engine, "dee"), ["ดี", "ดิ"]);
}

fn is_work_heavy() -> Lex {
    Lex::new()
        .word("งาน", "nga:n", 700)
        .word("หนัก", "nak", 300)
        .word("ไม่", "may", 5000)
        .word("ไหม", "may", 800)
        .pair("ไหม", "$", 640)
        .pair("ไม่", "$", 24)
}

#[test]
fn the_end_of_the_buffer_prefers_the_word_that_ends_sentences() {
    let engine = is_work_heavy().engine();
    assert_eq!(first(&engine, "ngannakmai"), "งานหนักไหม");
    // The same letters where the buffer does not end: the commoner word.
    assert_eq!(first(&engine, "mainak"), "ไม่หนัก");
    // And at the end with the sentence-end score switched off.
    let no_end = Weights {
        end_weight: 0.0,
        ..Weights::default()
    };
    let engine = Engine::with_weights(&is_work_heavy().bytes(), no_end).expect("lexicon");
    assert_eq!(first(&engine, "ngannakmai"), "งานหนักไม่");
}

fn he_or_rice() -> Lex {
    Lex::new()
        .word("เขา", "khaw", 3000)
        .word("ข้าว", "kha:w", 800)
        .word("กิน", "kin", 1000)
        .word("ดี", "di:", 900)
        .pair("กิน", "ข้าว", 400)
        .pair("^", "เขา", 300)
}

#[test]
fn the_word_before_the_buffer_changes_the_first_word() {
    let engine = he_or_rice().engine();
    let first_after = |left: &LeftContext| engine.convert("kao", left).full[0].text.clone();
    assert_eq!(first_after(&LeftContext::default()), "เขา");
    assert_eq!(first_after(&after("กิน")), "ข้าว");
    // A word that was never seen before ข้าว changes nothing.
    assert_eq!(first_after(&after("ดี")), "เขา");
    // Nor does a word the lexicon does not have.
    assert_eq!(first_after(&after("ปลา")), "เขา");
    assert_eq!(first_after(&at_start()), "เขา");
}

#[test]
fn a_known_sentence_start_wins_over_the_last_word() {
    let engine = he_or_rice().engine();
    let left = LeftContext {
        last_word: Some("กิน".into()),
        at_start: true,
    };
    assert_eq!(engine.convert("kao", &left).full[0].text, "เขา");
}

#[test]
fn a_committed_phrase_counts_as_its_last_word() {
    let engine = he_or_rice().engine();
    assert_eq!(engine.convert("kao", &after("เขากิน")).full[0].text, "ข้าว");
}

fn today() -> Lex {
    Lex::new()
        .word("วัน", "wan", 900)
        .word("นี้", "ni:", 800)
        .word("วันนี้", "wan.ni:", 500)
        .word("วา", "wa:", 30)
        .word("อี", "i:", 20)
}

#[test]
fn one_consonant_ends_a_syllable_and_starts_the_next() {
    let engine = today().engine();
    let doubled = convert(&engine, "wannee").full[0].clone();
    let shared = convert(&engine, "wanee").full[0].clone();
    assert_eq!(
        (doubled.text.as_str(), shared.text.as_str()),
        ("วันนี้", "วันนี้")
    );
    assert_eq!(shared.words[0].latin, 0..5);
    // Sharing is the dearer spelling of the same word, by exactly its cost in the table.
    let gap = shared.cost - doubled.cost;
    let sharing = SHARED_CONSONANT * Weights::default().spelling_weight;
    assert!((gap - sharing).abs() < 1e-3, "sharing cost {gap}");
}

#[test]
fn a_shared_consonant_loses_to_an_equal_reading_that_shares_nothing() {
    // วัน and วา are equally common, so วัน-นี้ and วา-นี้ differ only in spelling.
    let engine = Lex::new()
        .word("วัน", "wan", 900)
        .word("วา", "wa:", 900)
        .word("นี้", "ni:", 800)
        .engine();
    let conversion = convert(&engine, "wanee");
    assert_eq!(texts(&conversion.full), ["วานี้", "วันนี้"]);
    // The two words of the shared reading both own the `n`.
    let ranges: Vec<_> = conversion.full[1]
        .words
        .iter()
        .map(|w| w.latin.clone())
        .collect();
    assert_eq!(ranges, [0..3, 2..5]);
    assert_eq!(full(&engine, "wannee"), ["วันนี้"]);
    // As a first word alone, วัน is offered once: using up `wa`, which leaves `nee` to be
    // read. Using up `wan` would leave `ee`, and this lexicon has no word for that.
    let wan: Vec<_> = conversion
        .prefix
        .iter()
        .filter(|c| c.text == "วัน")
        .collect();
    assert_eq!(wan.len(), 1);
    assert_eq!((wan[0].latin_len, wan[0].words[0].latin.clone()), (2, 0..3));
}

#[test]
fn two_letters_that_spell_one_final_are_shared_together() {
    let engine = Lex::new()
        .word("ยังไง", "yang.ngay", 300)
        .word("ยัง", "yang", 900)
        .word("ไก่", "kay", 300)
        .engine();
    assert_eq!(first(&engine, "yangngai"), "ยังไง");
    assert_eq!(first(&engine, "yangai"), "ยังไง");
    // Read as written, the same letters are ยัน-ไก่ or ยัง-ไก่, which this lexicon lacks in
    // part: the g is never shared on its own.
    assert_ne!(first(&engine, "yangai"), "ยังไก่");
}

#[test]
fn an_apostrophe_forces_the_boundary() {
    let engine = today().engine();
    let conversion = convert(&engine, "wan'ee");
    assert_eq!(conversion.full[0].text, "วันอี");
    assert_eq!(conversion.full[0].latin_len, 6);
    let ranges: Vec<_> = conversion.full[0]
        .words
        .iter()
        .map(|w| w.latin.clone())
        .collect();
    assert_eq!(ranges, [0..4, 4..6]);
    assert_eq!(first(&engine, "wa'nee"), "วานี้");
    // An apostrophe where the boundary already is changes nothing.
    assert_eq!(first(&engine, "wan'nee"), "วันนี้");
    assert!(!full(&engine, "wan'ee").contains(&"วันนี้".to_string()));
}

#[test]
fn case_does_not_matter() {
    let engine = who_eats_eggs().word("ไข่ไก่", "khay.kay", 20).engine();
    let lower = convert(&engine, "kraikinkaikai");
    assert_eq!(convert(&engine, "KRAIKINKAIKAI"), lower);
    assert_eq!(convert(&engine, "KraiKinKaiKai"), lower);
    assert_eq!(lower.full[0].text, "ใครกินไข่ไก่");
}

fn far_or_who() -> Lex {
    Lex::new()
        .word("ใคร", "khray", 500)
        .word("ไกล", "klay", 300)
        .word("กระ", "kra", 100)
        .word("ครับ", "khrap", 50)
        .word("กิน", "kin", 800)
}

#[test]
fn prefix_readings_are_one_word_in_order_of_the_best_whole_reading_they_begin() {
    let engine = far_or_who().engine();
    let conversion = convert(&engine, "kraikin");
    assert_eq!(texts(&conversion.full), ["ใครกิน", "ไกลกิน"]);
    let prefix: Vec<(&str, usize)> = conversion
        .prefix
        .iter()
        .map(|c| (c.text.as_str(), c.latin_len))
        .collect();
    // ใคร and ไกล begin the two full readings, in their order; กระ begins none (nothing
    // reads `ikin`), so it comes last.
    assert_eq!(prefix, [("ใคร", 4), ("ไกล", 4), ("กระ", 3)]);
    for candidate in &conversion.prefix {
        assert_eq!(candidate.words.len(), 1);
        assert_eq!(candidate.words[0].latin, 0..candidate.latin_len);
        assert_eq!(candidate.words[0].text, candidate.text);
    }
    // A word that begins a whole reading costs what that reading costs.
    for rank in 0..2 {
        let (prefix, full) = (conversion.prefix[rank].cost, conversion.full[rank].cost);
        assert!((prefix - full).abs() < 1e-4, "{prefix} {full}");
    }
}

/// พอ and พ่อ sound the same and both begin readings of `popainai`; พบปะ is longer and
/// costs less on its own than the reading พ่อ begins, but nothing reads what it leaves.
fn father_goes_where() -> Lex {
    Lex::new()
        .word("พอ", "phoo", 900)
        .word("พ่อ", "phoo", 300)
        .word("พบปะ", "phop.pa", 600)
        .word("ไป", "pay", 900)
        .word("ไหน", "nay", 500)
}

#[test]
fn the_first_word_of_the_best_reading_comes_first_and_a_longer_dead_end_last() {
    let engine = father_goes_where().engine();
    let conversion = convert(&engine, "popainai");
    assert_eq!(texts(&conversion.full), ["พอไปไหน", "พ่อไปไหน"]);
    assert_eq!(texts(&conversion.prefix), ["พอ", "พ่อ", "พบปะ"]);
    assert_eq!(conversion.prefix[2].latin_len, 4);
    // Longest first would have put พบปะ first; by cost alone it would come before พ่อ.
    assert!(conversion.prefix[2].cost < conversion.prefix[1].cost);
}

#[test]
fn with_no_whole_reading_prefix_readings_go_by_their_own_cost() {
    let engine = father_goes_where().engine();
    let conversion = convert(&engine, "popazz");
    assert!(conversion.full.is_empty());
    assert_eq!(texts(&conversion.prefix), ["พอ", "พ่อ", "พบปะ"]);
    let costs: Vec<f32> = conversion.prefix.iter().map(|c| c.cost).collect();
    assert!(costs.is_sorted(), "{costs:?}");
}

#[test]
fn a_prefix_reading_never_repeats_a_full_reading() {
    let engine = far_or_who().engine();
    let conversion = convert(&engine, "krai");
    assert_eq!(texts(&conversion.full), ["ใคร", "ไกล"]);
    assert_eq!(texts(&conversion.prefix), ["กระ"]);
}

#[test]
fn the_lists_are_capped_and_homophones_past_the_cap_stay_reachable() {
    let mut lex = Lex::new();
    let thai = [
        "ก", "ข", "ค", "ฆ", "ง", "จ", "ฉ", "ช", "ซ", "ฌ", "ญ", "ฎ", "ฏ", "ฐ",
    ];
    let twenty: Vec<String> = thai
        .iter()
        .flat_map(|a| [format!("{a}า"), format!("{a}ะ")])
        .take(20)
        .collect();
    for (rank, word) in twenty.iter().enumerate() {
        lex = lex.word(word, "ka:", 400 - 10 * rank as u32);
    }
    let engine = lex.engine();
    let conversion = convert(&engine, "ka");
    assert_eq!(texts(&conversion.full), twenty[..FULL_LIMIT]);
    assert_eq!(
        texts(&conversion.prefix),
        twenty[FULL_LIMIT..FULL_LIMIT + PREFIX_LIMIT]
    );
    assert!(conversion.prefix.iter().all(|c| c.latin_len == 2));
}

#[test]
fn nothing_covers_a_buffer_the_lexicon_cannot_spell() {
    let engine = far_or_who().engine();
    let conversion = convert(&engine, "kraizzz");
    assert!(conversion.full.is_empty());
    // Nothing reads the rest, so each word goes by its own cost: ไกล is `klai`, and `krai`
    // spells it only by crossing r for l.
    assert_eq!(texts(&conversion.prefix), ["ใคร", "กระ", "ไกล"]);
    for unreadable in ["zzz", "", "'", "krai5", "1krai", "krai kin", "ใคร"] {
        let conversion = convert(&engine, unreadable);
        assert_eq!(conversion, Default::default(), "{unreadable:?}");
    }
    let too_long = "krai".repeat(17);
    assert_eq!(convert(&engine, &too_long), Default::default());
    assert_eq!(first(&engine, &"krai".repeat(16)), "ใคร".repeat(16));
}

fn cute() -> Lex {
    Lex::new()
        .word("นา", "na:", 800)
        .word("รัก", "rak", 900)
        .pair("นา", "รัก", 700)
        .word("น่ารัก", "na:.rak", 420)
}

#[test]
fn one_long_word_beats_its_fragments_because_each_word_costs() {
    // The fragments are a pair seen so often that, by counts alone, they are likelier than
    // the long word.
    let engine = cute().engine();
    assert_eq!(full(&engine, "narak"), ["น่ารัก", "นารัก"]);
    let free_words = Weights {
        word_cost: 0.0,
        ..Weights::default()
    };
    let engine = Engine::with_weights(&cute().bytes(), free_words).expect("lexicon");
    assert_eq!(full(&engine, "narak"), ["นารัก", "น่ารัก"]);
}

#[test]
fn a_reading_with_a_penalty_loses_to_the_same_sounds_without() {
    let engine = Lex::new()
        .word_with("ผลิต", "pha.lit", 300, 0, 0.0)
        .word_with("ผลิ", "pha.lit", 300, 0, 2.0)
        .engine();
    assert_eq!(full(&engine, "palit"), ["ผลิต", "ผลิ"]);
    let conversion = convert(&engine, "palit");
    let gap = conversion.full[1].cost - conversion.full[0].cost;
    assert!((gap - 2.0).abs() < 1e-3, "the penalty is {gap} in the cost");
}

#[test]
fn casual_counts_lift_a_word_formal_text_hardly_has() {
    let lex = || {
        Lex::new()
            .casual_totals(1_000, 200)
            .word_with("ป่า", "pa:", 800, 10, 0.0)
            .word_with("ป่ะ", "pa", 2, 150, 0.0)
    };
    assert_eq!(first(&lex().engine(), "pa"), "ป่ะ");
    let formal_only = Weights {
        casual_share: 0.0,
        ..Weights::default()
    };
    let engine = Engine::with_weights(&lex().bytes(), formal_only).expect("lexicon");
    assert_eq!(first(&engine, "pa"), "ป่า");
}

#[test]
fn the_same_input_gives_the_same_output() {
    let bytes = who_eats_eggs()
        .word("ไข่ไก่", "khay.kay", 20)
        .word("ไกล", "klay", 300)
        .word("ใกล้", "klay", 300)
        .word("ไคล", "khlay", 300)
        .bytes();
    let (one, two) = (
        Engine::new(&bytes).expect("lexicon"),
        Engine::new(&bytes).expect("lexicon"),
    );
    for latin in ["kraikinkaikai", "kai", "klai", "kaikaikaikaikai"] {
        let conversion = convert(&one, latin);
        assert!(!conversion.full.is_empty(), "{latin}");
        for _ in 0..3 {
            assert_eq!(convert(&one, latin), conversion, "{latin}");
        }
        assert_eq!(convert(&two, latin), conversion, "{latin}");
    }
    // Words that cost exactly the same come out in one order, every time.
    assert_eq!(full(&one, "klai")[..2], full(&two, "klai")[..2]);
}

#[test]
fn full_readings_are_distinct_and_in_order_of_cost() {
    let engine = who_eats_eggs()
        .word("ไข่ไก่", "khay.kay", 20)
        .word("ไกล", "klay", 300)
        .engine();
    let conversion = convert(&engine, "kraikinkaikai");
    assert_eq!(conversion.full.len(), FULL_LIMIT);
    for pair in conversion.full.windows(2) {
        assert!(pair[0].cost <= pair[1].cost);
    }
    let mut seen = texts(&conversion.full);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), FULL_LIMIT);
}

#[test]
fn the_explanation_adds_up_to_the_cost_of_the_first_candidate() {
    let engine = is_work_heavy().engine();
    let left = at_start();
    let best = engine.convert("ngannakmai", &left).full[0].clone();
    let explained = engine.explain("ngannakmai", &left).expect("a path");
    assert_eq!(explained.text, best.text);
    assert!((explained.total - best.cost).abs() < 1e-3);
    let parts: f32 = explained
        .words
        .iter()
        .map(|w| w.count + w.spelling + w.penalty + w.word - w.memory)
        .sum();
    assert!((parts + explained.end - explained.total).abs() < 1e-3);
    assert_eq!(explained.words.len(), 3);
    assert_eq!(explained.words[0].latin, 0..4);
    assert_eq!(explained.words[0].reading, kit::syls("nga:n"));
    // `ngan` is written with one `a` for a long vowel: that is its whole spelling cost.
    assert!(explained.words[0].spelling > 0.0);
    assert_eq!(explained.words[1].spelling, 0.0);
    assert!(!explained.words[2].pair_seen);
    assert!(explained.end > 0.0);

    // The answer that lost can be costed too, and costs more.
    let lost = engine
        .explain_text("ngannakmai", &left, "งานหนักไม่")
        .expect("the buffer spells it");
    assert_eq!(lost.text, "งานหนักไม่");
    assert!(lost.total > explained.total);
    assert!(lost.end > explained.end);
    assert_eq!(engine.explain_text("ngannakmai", &left, "งานหนัก"), None);
    assert_eq!(engine.explain("zzz", &left), None);
}

fn prefix_rest<'c>(engine: &Engine, latin: &'c str, word: &str) -> &'c str {
    let conversion = convert(engine, latin);
    let row = conversion
        .prefix
        .iter()
        .find(|row| row.text == word)
        .unwrap_or_else(|| panic!("`{latin}` does not offer {word} alone"));
    &latin[row.latin_len..]
}

#[test]
fn a_first_word_offered_alone_leaves_what_the_first_reading_leaves() {
    // `deeh` and `mar` also spell ดี and มา (a silent h, and `ar` for a long a), and the
    // rest each would leave, `ok` and `oy`, is a common word. The first reading of the
    // whole buffer takes the h or r, so the first word alone takes it too.
    let words = || {
        Lex::new()
            .word("ดี", "di:", 900)
            .word("หก", "hok", 50)
            .word("อก", "ok", 900)
            .word("มา", "ma:", 900)
            .word("ร้อย", "ro:y", 50)
            .word("อ้อย", "o:y", 900)
    };
    let engine = words().engine();
    let cases = [("deehok", "ดี", "ดีอก", "ok"), ("maroi", "มา", "มาอ้อย", "oi")];
    for (latin, word, lead, rest) in cases {
        assert_eq!(first(&engine, latin), lead);
        assert_eq!(prefix_rest(&engine, latin, word), rest, "{latin}");
    }
    // When the first reading does not begin with the word, a word readable with and
    // without a following h or r is offered without it, and the letter starts the next.
    let engine = words()
        .word("ดีอก", "di:.ok", 5000)
        .word("มาอ้อย", "ma:.o:y", 5000)
        .engine();
    for (latin, word, rest) in [("deehok", "ดี", "hok"), ("maroi", "มา", "roi")] {
        assert_ne!(convert(&engine, latin).full[0].words[0].text, word);
        assert_eq!(prefix_rest(&engine, latin, word), rest, "{latin}");
    }
}
