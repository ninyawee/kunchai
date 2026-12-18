//! The spelling table itself: which Latin letters people type for which Thai sound, and what
//! each choice costs. This file is data. To tune the decoder's spelling model, change a number
//! here; `latin.rs` only compiles and looks up what is written below.
//!
//! A cost is in the decoder's units (natural-log probability, before `Weights::
//! spelling_weight`). 0 is the usual way to write the sound. About 0.5 is a habit seen now
//! and then, 1 an occasional one, 2 and more a rare one. A syllable's cost is the sum of the
//! costs of its parts.
//!
//! The starting point is the variant table in the research note (romanization.report.md,
//! section 1), with the points docs/spec.md settles: the chat readings of `ee` and `oo`,
//! `kh ph th` aspirated only, `g bp dt` unaspirated only, `j` for จ, vowel length as a soft
//! cost, `or` for เออ.

use crate::phon::{Coda, Glide, Onset, Vowel};

/// In a length column: this spelling is never read with that length.
pub const NO: f32 = f32::INFINITY;

/// The consonant that ends one syllable also starts the next: `wanee` for วันนี้, `yangai`
/// for ยังไง, `sawadee` for สวัสดี. Added to the first of the two syllables.
pub const SHARED_CONSONANT: f32 = 0.7;

/// Added besides `SHARED_CONSONANT` when a tone digit is typed before the shared consonant
/// (`wa0nee3` for วันนี้): the digit ends the first syllable's vowel, and the consonant after
/// it both closes that syllable and starts the next, as it would with no digit there.
pub const SHARED_ACROSS_A_DIGIT: f32 = 3.0;

/// First consonants: letters, sound, cost.
///
/// Bare `k p t` are either the aspirated or the unaspirated sound at the same cost: nothing
/// in the spelling tells them apart, so the lexicon's counts decide.
///
/// `r` and `l` cross, but not equally. Casual Thai says ร as ล, so a word with ร is often
/// typed with `l` (`lok` for โรค); `r` for a word with ล is the rarer slip of correcting
/// the other way. Both cost enough that the letter typed wins between two common words.
#[rustfmt::skip]
pub const ONSETS: &[(&str, Onset, f32)] = &[
    ("",   Onset::None, 0.0),

    ("k",  Onset::K,    0.0),
    ("g",  Onset::K,    0.0),
    ("gk", Onset::K,    2.0),
    ("c",  Onset::K,    2.0),

    ("k",  Onset::Kh,   0.0),
    ("kh", Onset::Kh,   0.0),
    ("c",  Onset::Kh,   2.0),
    ("q",  Onset::Kh,   2.5),

    ("ng", Onset::Ng,   0.0),

    ("j",  Onset::C,    0.0),
    ("ch", Onset::C,    0.5),
    ("jh", Onset::C,    2.0),
    ("c",  Onset::C,    2.0),

    ("ch", Onset::Ch,   0.0),
    ("sh", Onset::Ch,   0.8),

    ("s",  Onset::S,    0.0),
    ("z",  Onset::S,    2.0),
    ("c",  Onset::S,    2.5),
    ("x",  Onset::S,    2.5),

    ("y",  Onset::Y,    0.0),

    ("d",  Onset::D,    0.0),

    ("t",  Onset::T,    0.0),
    ("dt", Onset::T,    0.0),

    ("t",  Onset::Th,   0.0),
    ("th", Onset::Th,   0.0),

    ("n",  Onset::N,    0.0),
    ("nh", Onset::N,    0.8),

    ("b",  Onset::B,    0.0),

    ("p",  Onset::P,    0.0),
    ("bp", Onset::P,    0.0),

    ("p",  Onset::Ph,   0.0),
    ("ph", Onset::Ph,   0.0),
    ("bh", Onset::Ph,   2.5),

    ("f",  Onset::F,    0.0),
    ("ph", Onset::F,    2.0),
    ("v",  Onset::F,    2.5),

    ("m",  Onset::M,    0.0),
    ("mh", Onset::M,    0.8),

    ("r",  Onset::R,    0.0),
    ("l",  Onset::R,    0.5),
    ("rh", Onset::R,    2.0),

    ("l",  Onset::L,    0.0),
    ("r",  Onset::L,    1.5),
    ("lh", Onset::L,    0.8),

    ("w",  Onset::W,    0.0),
    ("wh", Onset::W,    0.8),
    ("v",  Onset::W,    1.0),

    ("h",  Onset::H,    0.0),
];

/// The second consonant of a cluster: the letter typed after the first consonant (empty for
/// none), the sound it stands for, cost.
///
/// The empty rows are the dropped second consonant of casual speech and spelling: `pai` for
/// ปลาย, `kap` for ครับ. A typed `r` or `l` crosses to the other at a cost above dropping
/// it: a user who types the second consonant at all mostly types the one that is there.
#[rustfmt::skip]
pub const GLIDES: &[(&str, Glide, f32)] = &[
    ("",  Glide::None, 0.0),
    ("",  Glide::R,    0.8),
    ("",  Glide::L,    0.8),
    ("",  Glide::W,    2.0),

    ("r", Glide::R,    0.0),
    ("r", Glide::L,    1.0),

    ("l", Glide::L,    0.0),
    ("l", Glide::R,    1.0),

    ("w", Glide::W,    0.0),
];

/// Which first consonants take which second consonant, loanwords included (ฟรี, บล็อก,
/// ดราม่า). A combination not listed is never tried.
#[rustfmt::skip]
pub const CLUSTERS: &[(Onset, &[Glide])] = &[
    (Onset::K,  &[Glide::R, Glide::L, Glide::W]),
    (Onset::Kh, &[Glide::R, Glide::L, Glide::W]),
    (Onset::P,  &[Glide::R, Glide::L]),
    (Onset::Ph, &[Glide::R, Glide::L]),
    (Onset::B,  &[Glide::R, Glide::L]),
    (Onset::F,  &[Glide::R, Glide::L]),
    (Onset::T,  &[Glide::R]),
    (Onset::Th, &[Glide::R]),
    (Onset::D,  &[Glide::R]),
];

/// Vowels: letters, sound, cost when the vowel is short, cost when it is long.
///
/// Length is a preference, not a rule. A single letter leans short: a little for `a e o`,
/// which this style rarely marks (least for `a`: long aa is the commonest vowel and almost
/// never doubled), and more for `i u`, whose long forms are usually written `ee` and `oo`. A doubled or marked spelling (`aa ar ee oo`) leans long. The three
/// diphthongs are always long.
#[rustfmt::skip]
pub const VOWELS: &[(&str, Vowel, f32, f32)] = &[
    // อะ อา
    ("a",   Vowel::A,   0.0, 0.15),
    ("aa",  Vowel::A,   2.0, 0.0),
    ("ar",  Vowel::A,   NO,  0.0),
    ("ah",  Vowel::A,   0.5, 0.5),

    // อิ อี
    ("i",   Vowel::I,   0.0, 1.0),
    ("ee",  Vowel::I,   1.5, 0.0),
    ("ii",  Vowel::I,   2.0, 0.3),
    ("e",   Vowel::I,   2.5, 2.5),

    // อึ อือ
    ("ue",  Vowel::Ue,  0.0, 0.0),
    ("eu",  Vowel::Ue,  0.0, 0.0),
    // Short, never cheaper than `u` read as อุ: `kun` is คุณ before ขึ้น. Long, cheaper
    // than อู, as before: `su` is ซื้อ before สู่.
    ("u",   Vowel::Ue,  1.0, 0.8),
    ("ur",  Vowel::Ue,  NO,  1.0),
    ("uu",  Vowel::Ue,  2.0, 1.5),

    // อุ อู
    ("u",   Vowel::U,   0.0, 1.0),
    ("oo",  Vowel::U,   1.5, 0.0),
    ("uu",  Vowel::U,   2.0, 0.3),
    ("ou",  Vowel::U,   2.0, 2.0),

    // เอะ เอ
    ("e",   Vowel::E,   0.0, 0.3),
    ("eh",  Vowel::E,   0.5, 0.5),
    ("ae",  Vowel::E,   1.0, 0.8),

    // แอะ แอ
    ("ae",  Vowel::Ae,  0.0, 0.0),
    ("e",   Vowel::Ae,  0.8, 0.8),
    ("ea",  Vowel::Ae,  1.0, 1.0),
    ("eh",  Vowel::Ae,  1.0, 1.0),
    ("a",   Vowel::Ae,  1.5, 1.5),

    // โอะ โอ, and the unwritten vowel of คน
    ("o",   Vowel::O,   0.0, 0.3),
    ("oh",  Vowel::O,   0.5, 0.5),
    ("oe",  Vowel::O,   NO,  1.2),
    ("oa",  Vowel::O,   NO,  1.2),
    ("ow",  Vowel::O,   NO,  1.5),

    // เอาะ ออ
    ("or",  Vowel::Oo,  0.3, 0.0),
    ("o",   Vowel::Oo,  0.2, 0.2),
    ("aw",  Vowel::Oo,  0.7, 0.7),
    ("oh",  Vowel::Oo,  0.8, 0.8),
    ("au",  Vowel::Oo,  2.0, 2.0),

    // เออะ เออ
    ("er",  Vowel::Oe,  0.3, 0.0),
    ("oe",  Vowel::Oe,  0.5, 0.5),
    ("eu",  Vowel::Oe,  0.7, 0.7),
    ("ur",  Vowel::Oe,  0.7, 0.7),
    ("or",  Vowel::Oe,  1.0, 1.0),
    ("ir",  Vowel::Oe,  2.0, 2.0),
    ("uh",  Vowel::Oe,  2.0, 2.0),

    // เอีย
    ("ia",  Vowel::Ia,  NO,  0.0),
    ("ea",  Vowel::Ia,  NO,  0.5),
    ("ie",  Vowel::Ia,  NO,  0.7),
    ("ear", Vowel::Ia,  NO,  1.0),

    // เอือ
    ("uea", Vowel::Uea, NO,  0.0),
    ("eua", Vowel::Uea, NO,  0.0),
    ("ua",  Vowel::Uea, NO,  0.3),
    ("ue",  Vowel::Uea, NO,  1.0),

    // อัว
    ("ua",  Vowel::Ua,  NO,  0.0),
    ("uo",  Vowel::Ua,  NO,  2.0),
    ("oa",  Vowel::Ua,  NO,  2.0),
];

/// Vowel spellings that are only read this way before a final consonant (k t p n m ng), in
/// the same columns as `VOWELS`: the English "but" spelling of short a, `krub` for ครับ,
/// `gun` for กัน, `tum` for ทำ. It is a habit of English-taught spelling, not of this
/// user's, who writes short a as `a`; so it costs as much as an occasional habit, and a
/// plain `u` reading (ลูก for `luk`) wins between two common words.
#[rustfmt::skip]
pub const CLOSED_VOWELS: &[(&str, Vowel, f32, f32)] = &[
    ("u",   Vowel::A,   1.5, NO),
];

/// Finals: letters, sound, cost. Every vowel in `VOWELS` combines with every final here.
///
/// Thai has eight final sounds, and people type the letter the Thai spelling or the English
/// habit suggests, so many letters collapse into one sound.
#[rustfmt::skip]
pub const FINALS: &[(&str, Coda, f32)] = &[
    ("",   Coda::None, 0.0),
    ("h",  Coda::None, 0.6),

    ("k",  Coda::K,    0.0),
    ("g",  Coda::K,    0.3),
    ("ck", Coda::K,    1.0),
    ("c",  Coda::K,    1.5),
    ("kh", Coda::K,    1.5),

    ("t",  Coda::T,    0.0),
    ("d",  Coda::T,    0.0),
    ("s",  Coda::T,    0.6),
    ("th", Coda::T,    0.6),
    ("j",  Coda::T,    0.8),
    ("ch", Coda::T,    0.8),

    ("p",  Coda::P,    0.0),
    ("b",  Coda::P,    0.0),
    ("f",  Coda::P,    0.7),
    ("ph", Coda::P,    1.5),

    ("n",  Coda::N,    0.0),
    ("l",  Coda::N,    0.6),
    ("r",  Coda::N,    2.0),

    ("m",  Coda::M,    0.0),

    ("ng", Coda::Ng,   0.0),

    ("i",  Coda::Y,    0.0),
    ("y",  Coda::Y,    0.0),

    ("o",  Coda::W,    0.0),
    ("w",  Coda::W,    0.0),
    ("u",  Coda::W,    0.7),
];

/// Whole endings that are not a vowel from `VOWELS` plus a final from `FINALS`, or that are
/// commoner than that sum says: letters, vowel, final, cost when short, cost when long.
#[rustfmt::skip]
pub const RIMES: &[(&str, Vowel, Coda, f32, f32)] = &[
    // เอา อาว
    ("ow",  Vowel::A,   Coda::W,    0.0, 0.3),
    ("aow", Vowel::A,   Coda::W,    0.5, 0.5),

    // เอ at the end of a word: talay, wayla
    ("ay",  Vowel::E,   Coda::None, NO,  0.7),
    ("ey",  Vowel::E,   Coda::None, NO,  1.0),
    ("ei",  Vowel::E,   Coda::None, NO,  1.0),

    // อิว เอว แอว
    ("ew",  Vowel::I,   Coda::W,    0.7, NO),
    ("eaw", Vowel::E,   Coda::W,    1.0, 1.0),
    ("eaw", Vowel::Ae,  Coda::W,    0.3, 0.3),

    // เอียว
    ("iew", Vowel::Ia,  Coda::W,    NO,  0.0),
    ("eow", Vowel::Ia,  Coda::W,    NO,  0.5),
    ("eo",  Vowel::Ia,  Coda::W,    NO,  1.0),

    // อวย
    ("uey", Vowel::Ua,  Coda::Y,    NO,  0.7),
    ("uy",  Vowel::Ua,  Coda::Y,    NO,  1.0),

    // เอย
    ("oey", Vowel::Oe,  Coda::Y,    0.0, 0.0),
    ("oei", Vowel::Oe,  Coda::Y,    0.0, 0.0),
    ("eoy", Vowel::Oe,  Coda::Y,    0.2, 0.2),
    ("eoi", Vowel::Oe,  Coda::Y,    0.5, 0.5),
    ("ey",  Vowel::Oe,  Coda::Y,    1.0, 1.0),
    ("ei",  Vowel::Oe,  Coda::Y,    1.0, 1.0),
];
