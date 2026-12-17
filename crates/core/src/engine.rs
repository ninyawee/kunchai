//! The real engine: a lexicon, the decoder's weights and the user's memory, behind `Convert`.
//! See docs/spec.md, "Decoder".

use crate::convert::{Candidate, Conversion, Convert, LeftContext};
use crate::lexicon::{Lexicon, LexiconError};

pub struct Engine {
    #[allow(dead_code)]
    lexicon: Lexicon,
}

impl Engine {
    /// Builds an engine over lexicon bytes (the contents of `lexicon.bin`).
    pub fn new(lexicon_bytes: &[u8]) -> Result<Engine, LexiconError> {
        Ok(Engine {
            lexicon: Lexicon::from_bytes(lexicon_bytes)?,
        })
    }
}

impl Convert for Engine {
    fn convert(&self, _latin: &str, _left: &LeftContext) -> Conversion {
        Conversion::default()
    }

    fn learn(&mut self, _latin: &str, _picked: &Candidate) {}
}
