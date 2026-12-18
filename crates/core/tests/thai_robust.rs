//! The Thai readers on 20,000 strings of mixed Thai code points and junk: none may panic, and
//! each call must return after a bounded amount of work.

use std::time::{Duration, Instant};

use kunchai_core::thai::{g2p, parse_ipa, read_respelling};

/// A linear congruential generator, enough to make the strings repeatable.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// Characters the readers treat specially, and ones they should refuse.
const JUNK: &[char] = &[
    'a', 'k', 'Z', '0', '9', ' ', '-', '–', '.', ',', '/', '[', ']', '(', ')', '~', '+', 'ʔ', 'ː',
    'ʰ', 'ɕ', 'ŋ', 'ɔ', 'ɯ', 'ä', '˧', '˥', '˩', '\u{0361}', '\u{031A}', '\u{032F}', '\u{0303}',
    '\u{0304}', '\u{200B}', '\u{200D}', '\u{FEFF}', '\u{FFFD}', '\0', '\n', '\t', '漢', '🙂',
];

/// Well-formed input of each kind, to be damaged.
const SEEDS: &[&str] = &[
    "อนาคต",
    "กษัตริย์",
    "โทรศัพท์",
    "เกียรติยศ",
    "พฤษภาคม",
    "สร้างสรรค์",
    "ธรรมชาติ",
    "น้ำ",
    "ก็",
    "อะ-นา-คด",
    "ปฺระ-สาด",
    "หฺนัก",
    "เล็่ม",
    "ค̄อ-",
    "/ʔa˨˩.naː˧.kʰot̚˦˥/",
    "/t͡ɕʰɔːp̚˥˩/",
    "/mia̯w˩˩˦/",
    "[kʰä˥.näj˧ ~ kʰä˧.näj˧]",
    "[tu(ː)ä˧.kä̃ːn˧]",
    "/kot̚˨˩.t͡ɕʰa˦˥./",
];

/// Any code point of the Thai block, assigned or not.
fn thai(rng: &mut Lcg) -> char {
    char::from_u32(0x0E00 + rng.below(0x80) as u32).expect("the Thai block holds no surrogates")
}

/// A letter or sign Thai words are spelled with.
fn thai_spelling(rng: &mut Lcg) -> char {
    let c = char::from_u32(0x0E01 + rng.below(0x4E) as u32).expect("inside the Thai block");
    if ('\u{0E3B}'..='\u{0E3F}').contains(&c) {
        'ก'
    } else {
        c
    }
}

fn string(rng: &mut Lcg, case: usize) -> String {
    match case % 5 {
        0 => (0..1 + rng.below(40)).map(|_| thai(rng)).collect(),
        1 => (0..1 + rng.below(24)).map(|_| thai_spelling(rng)).collect(),
        2 => (0..rng.below(40))
            .map(|_| {
                if rng.below(3) == 0 {
                    rng.pick(JUNK)
                } else {
                    thai(rng)
                }
            })
            .collect(),
        3 => {
            let mut chars: Vec<char> = rng.pick(SEEDS).chars().collect();
            for _ in 0..1 + rng.below(4) {
                let at = rng.below(chars.len() + 1);
                let c = if rng.below(4) == 0 {
                    rng.pick(JUNK)
                } else {
                    thai_spelling(rng)
                };
                match rng.below(3) {
                    0 => chars.insert(at, c),
                    1 if at < chars.len() => chars[at] = c,
                    _ if at < chars.len() => drop(chars.remove(at)),
                    _ => {}
                }
            }
            chars.into_iter().collect()
        }
        _ => (0..60 + rng.below(140))
            .map(|_| thai_spelling(rng))
            .collect(),
    }
}

/// The most readings `g2p` returns, whatever it is asked for.
const MOST_READINGS: usize = 16;

/// No call comes near this: the slowest takes about a millisecond. A call that reaches it is
/// doing work that grows faster than its input.
const LONGEST_CALL: Duration = Duration::from_secs(2);

#[test]
fn no_input_panics_or_runs_away() {
    let mut rng = Lcg(0x6B75_6E63_6861_6921);
    let mut longest = Duration::ZERO;
    let mut slowest = String::new();
    let (mut read_as_ipa, mut read_as_respelling, mut read_as_spelling) = (0, 0, 0);
    for case in 0..20_000 {
        let text = string(&mut rng, case);
        let chars = text.chars().count();
        let k = [0, 1, 3, 16, usize::MAX][rng.below(5)];
        let started = Instant::now();

        let from_ipa = parse_ipa(&text);
        let from_respelling = read_respelling(&text);
        let readings = g2p(&text, k);

        let took = started.elapsed();
        if took > longest {
            longest = took;
            slowest = text.clone();
        }
        if let Some(syls) = &from_ipa {
            read_as_ipa += 1;
            assert!(syls.len() <= chars, "{text:?}");
        }
        if let Some(syls) = &from_respelling {
            read_as_respelling += 1;
            assert!(syls.len() <= chars, "{text:?}");
        }
        assert!(readings.len() <= k.min(MOST_READINGS), "{text:?}");
        if let Some(first) = readings.first() {
            read_as_spelling += 1;
            assert_eq!(first.penalty, 0.0, "{text:?}");
        }
        for reading in &readings {
            assert!(!reading.syls.is_empty(), "{text:?}");
            assert!(reading.syls.len() <= 3 * chars, "{text:?}");
            assert!(
                reading.penalty.is_finite() && reading.penalty >= 0.0,
                "{text:?}"
            );
        }
        for pair in readings.windows(2) {
            assert!(pair[0].penalty <= pair[1].penalty, "{text:?}");
        }
    }
    println!(
        "20000 strings: {read_as_ipa} read as IPA, {read_as_respelling} as respelling, \
         {read_as_spelling} as spelling; slowest call {longest:?} on {slowest:?}"
    );
    assert!(
        read_as_respelling > 100 && read_as_spelling > 100,
        "the strings are too far from Thai to exercise the readers"
    );
    assert!(
        longest < LONGEST_CALL,
        "one call took {longest:?} on {slowest:?}"
    );
}

/// The toned readers give what the plain ones give, with one tone per syllable, for any
/// string.
#[test]
fn toned_readers_agree_with_the_plain_ones() {
    use kunchai_core::thai::{g2p_toned, parse_ipa_toned, read_respelling_toned};
    let mut rng = Lcg(0x746F_6E65_7321);
    for case in 0..20_000 {
        let text = string(&mut rng, case);
        let k = [0, 1, 3, 16, usize::MAX][rng.below(5)];

        let toned = parse_ipa_toned(&text);
        let plain = toned.map(|t| t.into_iter().map(|(syl, _)| syl).collect::<Vec<_>>());
        assert_eq!(plain, parse_ipa(&text), "{text:?}");

        let toned = read_respelling_toned(&text);
        let plain = toned.map(|t| t.into_iter().map(|(syl, _)| syl).collect::<Vec<_>>());
        assert_eq!(plain, read_respelling(&text), "{text:?}");

        let toned = g2p_toned(&text, k);
        for (reading, tones) in &toned {
            assert_eq!(reading.syls.len(), tones.len(), "{text:?}");
        }
        let plain: Vec<_> = toned.into_iter().map(|(reading, _)| reading).collect();
        assert_eq!(plain, g2p(&text, k), "{text:?}");
    }
}
