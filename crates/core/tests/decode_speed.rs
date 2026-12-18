//! The speed gates of docs/spec.md, on a made-up lexicon the size of the real one: 60,000
//! words, 80,000 readings over their letters, a million word pairs (`decode_kit/made.rs` says
//! how it is made). Every seventh word is also said a second way that differs only in tone,
//! far more often than in the real lexicon (one word in 130), which brings the readings to
//! 88,600.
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

/// The median allowed for buffers of 2 to 4 letters, about four times what it measures.
const SHORT_MEDIAN_MICROS: u64 = 200;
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

/// Buffers of exactly `letters` letters and as many tone digits as they have syllables: each
/// a run of words typed with the tone of every syllable.
fn toned_buffers(made: &Made, letters: usize, count: usize, seed: u64) -> Vec<String> {
    let mut random = Random(seed);
    let typed = |buffer: &str| buffer.bytes().filter(u8::is_ascii_alphabetic).count();
    let mut found = Vec::new();
    while found.len() < count {
        let mut buffer = String::new();
        while typed(&buffer) < letters {
            buffer.push_str(&made.toned[random.skewed(8_000, 2.0)]);
        }
        if typed(&buffer) == letters && buffer.len() <= MAX_BUFFER {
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

/// No word known before the buffer, as a session converts the first one.
fn left_unknown() -> LeftContext {
    LeftContext::default()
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
    // The worst buffer of each length, and the median: about four times what it measures,
    // so that a large slowdown of the ordinary keystroke fails too.
    let gates = [
        (12, Duration::from_millis(3), Duration::from_micros(600)),
        (40, Duration::from_millis(15), Duration::from_micros(2500)),
    ];
    for (letters, limit, median) in gates {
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
        assert!(
            timing.median < median,
            "the median at {letters} letters is {:?}, over the {median:?} allowed",
            timing.median
        );
    }

    // The same with a tone digit after every syllable: the letters are what is searched, so
    // the limits are those of the same number of letters.
    for (letters, limit, median) in gates {
        let buffers = toned_buffers(&made, letters, 200, 0xbb67_ae85 + letters as u64);
        let timing = time_buffers(&engine, &buffers);
        println!(
            "{letters} letters with tone digits: median {:?}, worst {:?} ({}), {} of {} covered",
            timing.median,
            timing.worst,
            timing.worst_buffer,
            timing.covered,
            buffers.len()
        );
        assert_eq!(
            timing.covered,
            buffers.len(),
            "a buffer of whole words typed with their tones has a reading"
        );
        assert!(
            timing.worst < limit,
            "{} took {:?}, over the {limit:?} allowed for {letters} letters",
            timing.worst_buffer,
            timing.worst
        );
        assert!(
            timing.median < median,
            "the median at {letters} letters with tone digits is {:?}, over the {median:?} allowed",
            timing.median
        );
    }

    // Buffers that end in the middle of a word, so that the last word is completed: whole
    // words, then the first two to four letters of another.
    for (letters, limit, median) in gates {
        let mut random = Random(0x3c6e_f372 + letters as u64);
        let begun: Vec<String> = buffers(&made, letters, 200, 0x510e_527f + letters as u64)
            .into_iter()
            .map(|mut buffer| {
                let next = &made.spellings[random.skewed(8_000, 2.0)];
                let cut = 2 + random.next() as usize % 3;
                buffer.truncate(letters - cut.min(next.len()));
                buffer.push_str(&next[..cut.min(next.len())]);
                buffer
            })
            .collect();
        let timing = time_buffers(&engine, &begun);
        let completed = (begun.iter())
            .filter(|buffer| {
                !engine
                    .convert(buffer, &left_unknown())
                    .completions
                    .is_empty()
            })
            .count();
        println!(
            "{letters} letters ending inside a word: median {:?}, worst {:?} ({}), {completed} of {} completed",
            timing.median,
            timing.worst,
            timing.worst_buffer,
            begun.len()
        );
        assert!(
            completed > begun.len() / 2,
            "only {completed} of {} buffers that end inside a word were completed",
            begun.len()
        );
        assert!(
            timing.worst < limit,
            "{} took {:?}, over the {limit:?} allowed for {letters} letters",
            timing.worst_buffer,
            timing.worst
        );
        assert!(
            timing.median < median,
            "the median at {letters} letters ending inside a word is {:?}, over the {median:?} allowed",
            timing.median
        );
    }

    // The first two to four letters of a word: few letters, so the most words to complete.
    let mut random = Random(0x6a09_e667);
    let short: Vec<String> = (0..200)
        .map(|_| {
            let word = &made.spellings[random.skewed(8_000, 2.0)];
            let cut = 2 + random.next() as usize % 3;
            word[..cut.min(word.len())].to_string()
        })
        .collect();
    let timing = time_buffers(&engine, &short);
    println!(
        "2 to 4 letters: median {:?}, worst {:?} ({})",
        timing.median, timing.worst, timing.worst_buffer
    );
    assert!(
        timing.worst < Duration::from_millis(3),
        "{} took {:?}, over the 3ms allowed for 12 letters, let alone 4",
        timing.worst_buffer,
        timing.worst
    );
    assert!(
        timing.median < Duration::from_micros(SHORT_MEDIAN_MICROS),
        "the median at 2 to 4 letters is {:?}, over the {SHORT_MEDIAN_MICROS} µs allowed",
        timing.median
    );

    // Buffers made to match as much as they can, at the longest a session builds: the
    // commonest syllables over and over, and the letters with the most readings.
    let mut commonest = String::new();
    while commonest.len() < MAX_BUFFER {
        commonest.push_str(&made.spellings[commonest.len() % 5]);
    }
    commonest.truncate(MAX_BUFFER);
    // Some end in letters that begin many words, so that the last word is completed from
    // as many places as can be.
    let begun = ["kh", "kr", "s", "th", "pr", "ch"];
    let hard: Vec<String> = ["ka", "a", "kan", "pai", "kra", "o", "ua", "ng", "tang"]
        .iter()
        .map(|part| part.repeat(MAX_BUFFER / part.len()))
        .chain([commonest])
        .chain(begun.iter().map(|end| {
            let mut buffer = "kan".repeat(MAX_BUFFER / 3);
            buffer.truncate(MAX_BUFFER - end.len());
            buffer + end
        }))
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

    // The same kind of buffer with digits: a tone after every syllable, right or wrong, and
    // a single digit at the end of a buffer that is otherwise as hard as it gets. An open
    // syllable before each digit and a consonant after it, which may close it too
    // (`wa0na0ka0`, `sa1wa1dee0`), reads the most syllables across the digits.
    let toned_hard: Vec<String> = [
        "ka1",
        "a0",
        "kan2",
        "pai3",
        "kra4",
        "o1",
        "tang0",
        "wa0na0ka0",
        "ma0nee3",
        "sa1wa1dee0",
        "ta0ngo0",
    ]
    .iter()
    .map(|part| part.repeat(MAX_BUFFER / part.len()))
    .chain(["ka", "a", "kan", "ng"].iter().map(|part| {
        let mut buffer = part.repeat(MAX_BUFFER / part.len());
        buffer.truncate(MAX_BUFFER - 1);
        let letter = buffer
            .trim_end_matches(|c: char| !c.is_ascii_alphabetic())
            .len();
        buffer.truncate(letter);
        buffer + "2"
    }))
    .collect();
    let timing = time_buffers(&engine, &toned_hard);
    println!(
        "{MAX_BUFFER} characters with tone digits, worst cases: median {:?}, worst {:?} ({})",
        timing.median, timing.worst, timing.worst_buffer
    );
    assert!(
        timing.worst < Duration::from_millis(15),
        "{} took {:?}: the search bounds do not hold a worst case with digits",
        timing.worst_buffer,
        timing.worst
    );
}
