//! kunchai-core: Thai phonetic input.
//!
//! The user types Thai the way it sounds, in Latin letters, and gets Thai script. This crate is
//! the whole product: the sound model, the lexicon, the decoder and the key-in/state-out
//! session. It is built without the standard library (`no_std`, with `alloc`), so it cannot do
//! I/O, read a clock or start a thread, and it builds for `wasm32-unknown-unknown` as it
//! stands; a host hands it the lexicon as bytes.
//!
//! What it has to do is in `docs/spec.md`. Which module owns what is in `REPO.md`.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod convert;
pub mod decode;
pub mod engine;
pub mod latin;
pub mod lexicon;
pub mod memory;
pub mod num;
pub mod phon;
pub mod session;
pub mod thai;
pub mod toy;

/// What every module takes from `alloc`, in place of the standard prelude.
pub(crate) mod prelude {
    pub use alloc::format;
    pub use alloc::string::{String, ToString};
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}
