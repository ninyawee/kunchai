//! Rankings on the real lexicon that a small one cannot show, because they turn on the
//! counts. It builds the lexicon from `data/sources` for itself, as `gates_real.rs` does.

use kunchai_core::convert::{Convert, LeftContext};
use kunchai_core::engine::Engine;
use kunchai_lexgen::{Settings, write_lexicon};
use std::path::PathBuf;
use std::sync::OnceLock;

fn engine() -> Engine {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = BYTES.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("decode-lexicon.bin");
        let sources = root.join("data/sources");
        write_lexicon(
            &sources.to_string_lossy(),
            &out.to_string_lossy(),
            &Settings::default(),
        )
        .unwrap_or_else(|why| {
            panic!("CAUSE: the lexicon could not be built from data/sources: {why}")
        });
        std::fs::read(&out).expect("the lexicon just built is readable")
    });
    Engine::new(bytes).expect("the lexicon loads")
}

fn rows(engine: &Engine, latin: &str) -> Vec<String> {
    let conversion = engine.convert(latin, &LeftContext::default());
    conversion.full.into_iter().map(|row| row.text).collect()
}

#[test]
fn u_is_read_as_u_before_it_is_read_as_ue() {
    let engine = engine();
    // eval/gold.tsv lines 26 and 27: ขึ้น was first by 0.02 nats.
    for latin in ["kun", "khun"] {
        assert_eq!(rows(&engine, latin)[0], "คุณ", "CAUSE: `{latin}`");
    }
}

/// The short column alone decides `kun`: a long `u` still reads อือ before อู, so `su` after
/// ไป is ซื้อ (to buy), not สู่, as before.
#[test]
fn a_long_u_is_still_read_as_ue_before_uu() {
    let engine = engine();
    let after_go = LeftContext {
        last_word: Some("ไป".to_string()),
        at_start: false,
    };
    for (latin, left) in [("paisu", LeftContext::default()), ("su", after_go)] {
        let first = engine.convert(latin, &left).full[0].text.clone();
        assert!(first.ends_with("ซื้อ"), "CAUSE: `{latin}` gives {first}");
    }
}

/// `r` as a final n stays at 2.0: at 3.0, `nor` after จะ was เนอะ, not นอน (to sleep), and
/// `ahar` after ได้ was not อาหาร.
#[test]
fn or_after_a_word_can_still_be_o_and_a_final_n() {
    let engine = engine();
    let after = |word: &str| LeftContext {
        last_word: Some(word.to_string()),
        at_start: false,
    };
    for (word, latin, want) in [("จะ", "nor", "นอน"), ("ได้", "ahar", "อาหาร")]
    {
        let first = engine.convert(latin, &after(word)).full[0].text.clone();
        assert_eq!(first, want, "CAUSE: `{latin}` after {word}");
    }
}

/// The rows a session shows for `latin` typed with nothing before it, the raw Latin row left
/// out.
fn shown(engine: &Engine, latin: &str) -> Vec<String> {
    let conversion = engine.convert(latin, &LeftContext::default());
    let (rows, raw_at) = kunchai_core::session::rows(latin, conversion);
    (rows.into_iter().enumerate())
        .filter(|(at, _)| *at != raw_at)
        .map(|(_, row)| row.text)
        .collect()
}

/// Where `text` stands among the rows, if it is there at all.
fn row_of(rows: &[String], text: &str) -> Option<usize> {
    rows.iter().position(|row| row == text)
}

/// A page holds the raw Latin row too, so five readings fit on it.
const ON_PAGE: usize = kunchai_core::session::PAGE_SIZE - 1;

/// `sawasd` spells no reading: its `d` begins ดี and nothing else (the user's own report).
#[test]
fn a_word_not_typed_to_its_end_is_offered_completed() {
    let engine = engine();
    let rows = shown(&engine, "sawasd");
    assert_eq!(rows[0], "สวัสดี", "CAUSE: `sawasd` gives {rows:?}");
    for latin in ["sawas'd", "SawasD"] {
        let rows = shown(&engine, latin);
        assert_eq!(rows[0], "สวัสดี", "CAUSE: `{latin}` gives {rows:?}");
    }
}

/// The examples the completion was built for: each is on the first page.
#[test]
fn the_wanted_completion_is_on_the_first_page() {
    let engine = engine();
    let cases = [
        ("sawas", "สวัสดี", ON_PAGE),
        ("sawat", "สวัสดี", ON_PAGE),
        ("khobkhu", "ขอบคุณ", ON_PAGE),
        ("kobku", "ขอบคุณ", ON_PAGE),
        ("kobk", "ขอบคุณ", 2),
        ("khobk", "ขอบคุณ", 2),
        ("kunmaecho", "คุณแม่ชอบ", ON_PAGE),
        ("tamma", "ทำไม", ON_PAGE),
        ("sabaid", "สบายดี", ON_PAGE),
    ];
    for (latin, want, within) in cases {
        let rows = shown(&engine, latin);
        let at = row_of(&rows, want);
        assert!(
            at.is_some_and(|at| at < within),
            "CAUSE: `{latin}` has {want} at {at:?}, wanted in the first {within}: {rows:?}"
        );
    }
}

/// A reading that spells every letter stays first: a completion only joins it.
#[test]
fn a_reading_of_every_letter_stays_first() {
    let engine = engine();
    for (latin, first) in [("sawas", "สวัสดิ์"), ("sawasdee", "สวัสดี"), ("kon", "คน")]
    {
        let rows = shown(&engine, latin);
        assert_eq!(rows[0], first, "CAUSE: `{latin}` gives {rows:?}");
    }
}

/// One letter typed is too little to complete from, and so is one letter after a word.
#[test]
fn one_letter_is_not_completed() {
    let engine = engine();
    for latin in ["k", "s", "a", "d"] {
        let conversion = engine.convert(latin, &LeftContext::default());
        assert_eq!(conversion.completions, [], "CAUSE: `{latin}`");
    }
    let conversion = engine.convert("kok", &LeftContext::default());
    for completion in &conversion.completions {
        let last = completion.words.last().expect("a completion has words");
        assert!(last.latin.len() >= 2, "CAUSE: `kok` gives {completion:?}");
    }
}

/// Every piece of `eval/gold.tsv`, as typed and one to three letters short.
fn gold_buffers() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join("eval/gold.tsv")).expect("eval/gold.tsv");
    let mut buffers: Vec<String> = (text.lines().skip(1))
        .filter_map(|line| line.split('\t').next())
        .flat_map(|latin| latin.split(' ').map(str::to_string).collect::<Vec<_>>())
        .filter(|piece| !piece.is_empty())
        .flat_map(|piece| {
            (0..4)
                .filter(|cut| piece.len() > cut + 1)
                .map(|cut| piece[..piece.len() - cut].to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    buffers.sort();
    buffers.dedup();
    buffers
}

/// Docs/spec.md, "Decoder": the last word of a completion is not typed to its end. Letters
/// that spell it in full make it a reading, even where a longer spelling of its last
/// syllable exists (`nee` of `neeh`, `ka` of `kah`): no completed word is a one-word reading
/// of its own letters typed alone.
#[test]
fn a_completed_word_is_never_spelled_to_its_end_by_its_letters() {
    let engine = engine();
    let left = LeftContext::default();
    let mut seen = 0;
    for latin in gold_buffers() {
        for completion in engine.convert(&latin, &left).completions {
            let last = completion.words.last().expect("a completion has words");
            let letters = &latin[last.latin.clone()];
            let alone = engine.convert(letters, &left);
            let read = (alone.full.iter().chain(&alone.prefix)).any(|row| {
                row.words.len() == 1 && row.text == last.text && row.latin_len == letters.len()
            });
            assert!(
                !read,
                "CAUSE: `{letters}` spells {} in full, yet `{latin}` offers {} as a completion",
                last.text, completion.text
            );
            seen += 1;
        }
    }
    assert!(seen > 5000, "{seen} completions looked at");
    // `nee` spells นี่, and `annee` reads it, not completes it.
    let conversion = engine.convert("annee", &left);
    assert!(conversion.completions.iter().all(|row| row.text != "อั้นนี่"));
}

/// Docs/spec.md, "Decoder": at most 5 completions, one for each completed word.
#[test]
fn completions_are_at_most_five_each_completing_its_own_word() {
    let engine = engine();
    let left = LeftContext::default();
    let mut five = 0;
    for latin in gold_buffers() {
        let completions = engine.convert(&latin, &left).completions;
        assert!(completions.len() <= 5, "CAUSE: `{latin}`: {completions:?}");
        five += usize::from(completions.len() == 5);
        let mut words: Vec<&str> = (completions.iter())
            .filter_map(|row| row.words.last())
            .map(|word| word.text.as_str())
            .collect();
        words.sort_unstable();
        let all = words.len();
        words.dedup();
        assert_eq!(words.len(), all, "CAUSE: `{latin}` completes a word twice");
    }
    assert!(five > 1000, "{five} buffers with five completions");
}

/// Docs/spec.md, "Decoder": a word the user's memory holds for the letters is completed
/// even when it is not among the likeliest words that begin with them.
#[test]
fn a_remembered_word_is_completed_however_unlikely() {
    let mut engine = engine();
    let left = LeftContext::default();
    let rare = "ขนมครก";
    assert!(
        (engine.convert("kh", &left).completions.iter()).all(|row| row.text != rare),
        "pick a rarer word for this test"
    );
    engine.import_memory(&format!("kh\t\t{rare}\t1\t1600\t1\n"));
    assert!(
        (engine.convert("kh", &left).completions.iter()).any(|row| row.text == rare),
        "CAUSE: the remembered {rare} is not completed from `kh`"
    );
}

/// Docs/spec.md, "Learning": `antar` only begins the word อันตรา, though it spells อัน ตรา,
/// which joined is the same text. Picked twice, that text is the first row: as the reading
/// the favourite puts first, so it is not offered again as a completion.
#[test]
fn a_completion_whose_text_the_letters_spell_as_other_words_is_first_after_two_picks() {
    let mut engine = engine();
    let left = LeftContext::default();
    assert!((engine.convert("antar", &left).completions.iter()).any(|row| row.text == "อันตรา"));
    engine.import_memory("antar\t\tอันตรา\t2\t0\t1\n");
    let rows = shown(&engine, "antar");
    assert_eq!(rows[0], "อันตรา", "CAUSE: {rows:?}");
    assert_eq!(rows.iter().filter(|row| *row == "อันตรา").count(), 1);
}
