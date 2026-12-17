//! The speed gates of docs/spec.md, on a made-up lexicon the size of the real one: 60,000
//! words, 80,000 readings, a million word pairs (`decode_kit/made.rs` says how it is made).
//! Run with
//! `cargo test --release -p kunchai-core --test decode_speed -- --ignored --nocapture`.

#[path = "decode_kit/mod.rs"]
mod kit;

use kit::made::{Made, Random, make_lexicon};
use kunchai_core::convert::{Convert, LeftContext, MAX_BUFFER};
use kunchai_core::engine::Engine;
use kunchai_core::lexicon::Lexicon;
use std::time::{Duration, Instant};

const WORDS: usize = 60_000;
const PAIRS: usize = 1_000_000;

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
    let made = make_lexicon(WORDS, PAIRS);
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
