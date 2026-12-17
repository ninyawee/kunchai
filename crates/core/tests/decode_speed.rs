//! The speed gates of docs/spec.md, on a made-up lexicon the size of the real one: 60,000
//! words, 80,000 readings, a million word pairs. Run with
//! `cargo test --release -p kunchai-core --test decode_speed -- --ignored --nocapture`.
//!
//! The lexicon is drawn from a fixed seed. Syllables are made from sounds with frequencies
//! like Thai's, words from syllables with a skew that gives the commonest syllable some
//! thirty one-syllable words, as toneless Thai has. Buffers are words spelled the way the
//! user types (bare `k p t`, no vowel length), so every stretch is as ambiguous as real input.

use kunchai_core::convert::{Convert, LeftContext, MAX_BUFFER};
use kunchai_core::engine::Engine;
use kunchai_core::lexicon::{Lexicon, LexiconBuilder};
use kunchai_core::phon::{Coda, Glide, Onset, Reading, Syl, Vowel};
use std::time::{Duration, Instant};

const WORDS: usize = 60_000;
const PAIRS: usize = 1_000_000;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `0..1`.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An index below `len`, low indexes far likelier: the higher `skew`, the more so.
    fn skewed(&mut self, len: usize, skew: f64) -> usize {
        ((self.unit().powf(skew) * len as f64) as usize).min(len - 1)
    }

    /// One of `choices`, each as likely as its weight.
    fn weighted<T: Copy>(&mut self, choices: &[(T, u32)]) -> T {
        let total: u32 = choices.iter().map(|choice| choice.1).sum();
        let mut left = (self.next() % u64::from(total)) as u32;
        for &(value, weight) in choices {
            if left < weight {
                return value;
            }
            left -= weight;
        }
        choices[0].0
    }
}

#[rustfmt::skip]
const ONSETS: &[(Onset, u32)] = &[
    (Onset::K, 9), (Onset::Kh, 9), (Onset::T, 6), (Onset::Th, 7), (Onset::P, 6),
    (Onset::Ph, 6), (Onset::S, 8), (Onset::N, 7), (Onset::M, 6), (Onset::R, 6),
    (Onset::L, 6), (Onset::C, 5), (Onset::Ch, 5), (Onset::H, 4), (Onset::W, 4),
    (Onset::Y, 3), (Onset::D, 4), (Onset::B, 4), (Onset::Ng, 2), (Onset::F, 1),
    (Onset::None, 4),
];

#[rustfmt::skip]
const VOWELS: &[(Vowel, u32)] = &[
    (Vowel::A, 30), (Vowel::I, 10), (Vowel::Ue, 4), (Vowel::U, 8), (Vowel::E, 7),
    (Vowel::Ae, 5), (Vowel::O, 10), (Vowel::Oo, 9), (Vowel::Oe, 3), (Vowel::Ia, 5),
    (Vowel::Uea, 3), (Vowel::Ua, 4),
];

#[rustfmt::skip]
const CODAS: &[(Coda, u32)] = &[
    (Coda::None, 30), (Coda::N, 12), (Coda::Ng, 12), (Coda::K, 8), (Coda::T, 8),
    (Coda::P, 4), (Coda::M, 7), (Coda::Y, 10), (Coda::W, 9),
];

fn syllable(random: &mut Random) -> Syl {
    let onset = random.weighted(ONSETS);
    let glides: &[(Glide, u32)] = match onset {
        Onset::K | Onset::Kh => &[
            (Glide::None, 80),
            (Glide::R, 9),
            (Glide::L, 7),
            (Glide::W, 4),
        ],
        Onset::P | Onset::Ph => &[(Glide::None, 84), (Glide::R, 9), (Glide::L, 7)],
        Onset::T => &[(Glide::None, 92), (Glide::R, 8)],
        _ => &[(Glide::None, 1)],
    };
    let glide = random.weighted(glides);
    let long = random.next().is_multiple_of(2);
    Syl::new(
        onset,
        glide,
        random.weighted(VOWELS),
        long,
        random.weighted(CODAS),
    )
}

/// The syllable as this user would type it: no aspiration marks, no vowel length.
fn typed(syl: Syl, out: &mut String) {
    out.push_str(match syl.onset() {
        Onset::None => "",
        Onset::K | Onset::Kh => "k",
        Onset::Ng => "ng",
        Onset::C => "j",
        Onset::Ch => "ch",
        Onset::S => "s",
        Onset::Y => "y",
        Onset::D => "d",
        Onset::T | Onset::Th => "t",
        Onset::N => "n",
        Onset::B => "b",
        Onset::P | Onset::Ph => "p",
        Onset::F => "f",
        Onset::M => "m",
        Onset::R => "r",
        Onset::L => "l",
        Onset::W => "w",
        Onset::H => "h",
    });
    out.push_str(match syl.glide() {
        Glide::None => "",
        Glide::R => "r",
        Glide::L => "l",
        Glide::W => "w",
    });
    out.push_str(match syl.vowel() {
        Vowel::A => "a",
        Vowel::I => "i",
        Vowel::Ue => "ue",
        Vowel::U => "u",
        Vowel::E => "e",
        Vowel::Ae => "ae",
        Vowel::O | Vowel::Oo => "o",
        Vowel::Oe => "er",
        Vowel::Ia => "ia",
        Vowel::Uea => "uea",
        Vowel::Ua => "ua",
    });
    out.push_str(match syl.coda() {
        Coda::None => "",
        Coda::K => "k",
        Coda::T => "t",
        Coda::P => "p",
        Coda::N => "n",
        Coda::M => "m",
        Coda::Ng => "ng",
        Coda::Y => "i",
        Coda::W => "o",
    });
}

/// A Thai-script name for word `number`, different for every number.
fn name(mut number: usize) -> String {
    let letters: Vec<char> = "กขคงจฉชซดตถทนบปผพฟมยรลวสหอ".chars().collect();
    let mut text = String::new();
    loop {
        text.push(letters[number % letters.len()]);
        number /= letters.len();
        if number == 0 {
            return text;
        }
    }
}

struct Made {
    bytes: Vec<u8>,
    /// Each word as typed, commonest words first.
    spellings: Vec<String>,
}

fn make_lexicon() -> Made {
    let mut random = Random(0x853c_49e6_748f_ea9b);
    let mut inventory: Vec<Syl> = Vec::new();
    while inventory.len() < 2_600 {
        let syl = syllable(&mut random);
        if !inventory.contains(&syl) {
            inventory.push(syl);
        }
    }

    let mut builder = LexiconBuilder::new();
    let mut ids = Vec::with_capacity(WORDS);
    let mut spellings = vec![String::new(); WORDS];
    let mut tokens = 0u64;
    for number in 0..WORDS {
        let length = random.weighted(&[(1usize, 9), (2, 38), (3, 28), (4, 15), (5, 6), (6, 4)]);
        let said = |random: &mut Random| -> Vec<Syl> {
            (0..length)
                .map(|_| inventory[random.skewed(inventory.len(), 1.5)])
                .collect()
        };
        let syls = said(&mut random);
        // The word's place in the order of frequency, a fixed shuffle of its number.
        let rank = number * 7919 % WORDS;
        let formal = (3_000_000 / (rank + 1)) as u32;
        let casual = (400_000 / ((rank * 31 + 7) % WORDS + 1)) as u32;
        tokens += u64::from(formal);
        typed_word(&syls, &mut spellings[rank]);
        let mut readings = vec![Reading { syls, penalty: 0.0 }];
        if number % 3 == 0 {
            readings.push(Reading {
                syls: said(&mut random),
                penalty: 1.5,
            });
        }
        ids.push(builder.add_word(&name(number), formal, casual, &readings));
    }
    builder.set_totals(tokens * 2, tokens / 5);
    builder.set_sentences(tokens / 8, tokens / 40);

    // Pairs: common words are seen before and after many others.
    let by_rank: Vec<usize> = {
        let mut order = vec![0; WORDS];
        for number in 0..WORDS {
            order[number * 7919 % WORDS] = number;
        }
        order
    };
    for _ in 0..PAIRS + PAIRS / 8 {
        let prev = ids[by_rank[random.skewed(WORDS, 3.0)]];
        let next = ids[by_rank[random.skewed(WORDS, 3.0)]];
        let count = 5 + (random.next() % 40) as u32;
        match random.next() % 50 {
            0 => builder.add_bigram(None, next, count, count / 6),
            1 => builder.add_bigram(prev, None, count, count / 6),
            _ => builder.add_bigram(prev, next, count, count / 6),
        }
    }
    Made {
        bytes: builder.build(),
        spellings,
    }
}

fn typed_word(syls: &[Syl], out: &mut String) {
    for &syl in syls {
        typed(syl, out);
    }
}

/// Buffers of exactly `letters` letters, each a run of words as typed, mostly common ones.
fn buffers(made: &Made, letters: usize, count: usize, seed: u64) -> Vec<String> {
    let mut random = Random(seed);
    let mut found = Vec::new();
    while found.len() < count {
        let mut buffer = String::new();
        while buffer.len() < letters {
            buffer.push_str(&made.spellings[random.skewed(8_000, 2.0)]);
        }
        if buffer.len() == letters {
            found.push(buffer);
        }
    }
    found
}

/// The shortest of three runs, to leave out what the machine was doing besides.
fn time<T>(mut run: impl FnMut() -> T) -> Duration {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(run());
            start.elapsed()
        })
        .min()
        .expect("three runs")
}

struct Timing {
    median: Duration,
    worst: Duration,
    worst_buffer: String,
    covered: usize,
}

fn time_buffers(engine: &Engine, buffers: &[String]) -> Timing {
    let left = LeftContext {
        last_word: None,
        at_start: true,
    };
    let mut times: Vec<(Duration, &String)> = buffers
        .iter()
        .map(|buffer| (time(|| engine.convert(buffer, &left)), buffer))
        .collect();
    times.sort();
    let covered = buffers
        .iter()
        .filter(|buffer| !engine.convert(buffer, &left).full.is_empty())
        .count();
    let (worst, worst_buffer) = times[times.len() - 1];
    Timing {
        median: times[times.len() / 2].0,
        worst,
        worst_buffer: worst_buffer.clone(),
        covered,
    }
}

#[test]
#[ignore = "a speed gate: run in a release build"]
fn the_lexicon_loads_and_buffers_convert_within_the_spec() {
    if cfg!(debug_assertions) {
        panic!("the speed gates are for a release build: add --release");
    }
    let made = make_lexicon();
    let lexicon = Lexicon::from_bytes(&made.bytes).expect("the made lexicon");
    println!(
        "lexicon: {} words, {} readings, {} pairs, {} sound nodes, {:.2} MB",
        lexicon.len(),
        lexicon.reading_count(),
        lexicon.pair_count(),
        lexicon.sounds().len(),
        made.bytes.len() as f64 / 1e6
    );
    assert_eq!(lexicon.len(), WORDS);
    // A few second readings come out the same as the first and are merged.
    assert!(
        lexicon.reading_count() > 79_900,
        "{} readings",
        lexicon.reading_count()
    );
    assert!(
        lexicon.pair_count() >= PAIRS,
        "{} pairs",
        lexicon.pair_count()
    );
    assert!(made.bytes.len() < 12_000_000, "{} bytes", made.bytes.len());

    let load = time(|| {
        Engine::new(&made.bytes)
            .expect("the made lexicon")
            .lexicon()
            .len()
    });
    println!("load: {load:?}");
    assert!(load < Duration::from_millis(150), "loading took {load:?}");

    let engine = Engine::new(&made.bytes).expect("the made lexicon");
    let gates = [
        (12, Duration::from_millis(3)),
        (40, Duration::from_millis(15)),
    ];
    for (letters, limit) in gates {
        let buffers = buffers(&made, letters, 200, 0x9e37_79b9 + letters as u64);
        let timing = time_buffers(&engine, &buffers);
        println!(
            "{letters} letters: median {:?}, worst {:?} ({}), {} of {} covered",
            timing.median,
            timing.worst,
            timing.worst_buffer,
            timing.covered,
            buffers.len()
        );
        assert_eq!(
            timing.covered,
            buffers.len(),
            "a buffer of whole words has a reading"
        );
        assert!(
            timing.worst < limit,
            "{} took {:?}, over the {limit:?} allowed for {letters} letters",
            timing.worst_buffer,
            timing.worst
        );
    }

    // Buffers made to match as much as they can, at the longest a session builds: the
    // commonest syllables over and over, and the letters with the most readings.
    let mut commonest = String::new();
    while commonest.len() < MAX_BUFFER {
        commonest.push_str(&made.spellings[commonest.len() % 5]);
    }
    commonest.truncate(MAX_BUFFER);
    let hard: Vec<String> = ["ka", "a", "kan", "pai", "kra", "o", "ua", "ng", "tang"]
        .iter()
        .map(|part| part.repeat(MAX_BUFFER / part.len()))
        .chain([commonest])
        .collect();
    let timing = time_buffers(&engine, &hard);
    println!(
        "{MAX_BUFFER} letters, worst cases: median {:?}, worst {:?} ({})",
        timing.median, timing.worst, timing.worst_buffer
    );
    assert!(
        timing.worst < Duration::from_millis(15),
        "{} took {:?}: the search bounds do not hold a worst case",
        timing.worst_buffer,
        timing.worst
    );
}
