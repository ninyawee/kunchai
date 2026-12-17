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
