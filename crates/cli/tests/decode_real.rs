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

#[test]
fn or_is_the_vowel_oo_before_it_is_o_and_a_final_n() {
    let engine = engine();
    // ขอ was fourth, behind คน read with its final n typed as r.
    let kor = rows(&engine, "kor");
    let at = |text: &str| kor.iter().position(|row| row == text);
    assert!(
        at("ขอ").is_some_and(|want| at("คน").is_none_or(|other| want < other)),
        "CAUSE: {kor:?}"
    );
}
