//! kunchai-core: Thai phonetic input.
//!
//! The user types Thai the way it sounds, in Latin letters, and gets Thai script. This crate is
//! the whole product: the sound model, the lexicon, the decoder and the key-in/state-out
//! session. It does no I/O, reads no clock and starts no thread, so it builds for
//! `wasm32-unknown-unknown` as it stands; a host hands it the lexicon as bytes.
//!
//! What it has to do is in `docs/spec.md`. Which module owns what is in `REPO.md`.

pub mod convert;
pub mod decode;
pub mod engine;
pub mod latin;
pub mod lexicon;
pub mod memory;
pub mod phon;
pub mod session;
pub mod thai;
pub mod toy;
