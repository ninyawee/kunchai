//! Ordinary Thai spelling to sound, by rule.
//!
//! A word is searched as a path over its characters. Each step (`Edge`) reads one written
//! syllable, sometimes with a short unwritten one before or after it, and has a cost; the
//! cheapest paths are the readings. Costs are in hundredths so that sums and ties are exact.

use super::chars::{
    self, Class, MAI_CHATTAWA, MAI_EK, MAI_TAIKHU, MAI_THO, MAI_TRI, NIKHAHIT, THANTHAKHAT,
    attaches_to_consonant, is_consonant, is_post_vowel, is_pre_vowel, is_sonorant, is_tone_mark,
    is_vowel_mark, takes_leading_ho,
};
use super::frames::{Finals, Rime, rimes};
use super::tone;
use crate::phon::{Coda, Glide, Onset, Reading, Syl, Tone, Vowel};
use crate::prelude::*;

/// Longest word read, in characters after normalising. Longer input has no reading: no Thai
/// word comes near this, and the cap bounds the work for any input.
pub(super) const MAX_CHARS: usize = 96;

/// Most readings returned, whatever `k` asks for.
pub(super) const MAX_READINGS: usize = 16;

/// A consonant read with an unwritten short a (ส in สบาย).
const BARE_A: i32 = 100;
/// More for that reading when the consonant ends the word.
const BARE_AT_END: i32 = 250;
/// A syllable with no written vowel (คน, กร) before the end of the word, and at the end.
const UNWRITTEN_MID_WORD: i32 = 105;
const UNWRITTEN_AT_END: i32 = 60;
/// A cluster only loan words begin with.
const LOAN_CLUSTER: i32 = 40;
/// ทร read s outside the words known to have it, and ทร read as the cluster thr.
const THO_RO_AS_SO: i32 = 150;
const THO_RO_CLUSTER: i32 = 20;
/// A silent ร after a final (บัตร), before the end of the word and at the end.
const SILENT_RO: i32 = 70;
const SILENT_RO_AT_END: i32 = 30;
/// One silenced consonant under a thanthakhat; a longer silent group costs twice this.
const SILENT_GROUP_LETTER: i32 = 10;
/// A final that is said again as a syllable of its own (ผล-ละ-ไม้).
const LINKING: i32 = 130;
/// A consonant read with an unwritten ɔː before ร (มรดก), and a bare cluster (จัก-กระ-).
const BARE_OO_BEFORE_RO: i32 = 120;
const BARE_CLUSTER: i32 = 120;
/// A stop that closes one syllable and opens the next with ร (จักรี).
const SHARED_STOP: i32 = 80;
/// A final ร before the end of the word, where ร more often opens a syllable (วารสาร).
const FINAL_RO_MID_WORD: i32 = 150;
/// The fixed prefixes อุป- ปริ- เอก-, and การ- ความ- before อ.
const INDIC_PREFIX: i32 = -10;
const NOUN_PREFIX: i32 = -105;

/// Words written with a short a that is said long.
const LONG_A: &[(&str, char)] = &[
    ("ไม", MAI_THO),
    ("ได", MAI_THO),
    ("ใต", MAI_THO),
    ("ไหว", MAI_THO),
    ("นำ", MAI_THO),
    ("เกลา", MAI_THO),
    ("เจา", MAI_THO),
    ("เชา", MAI_THO),
    ("เทา", MAI_THO),
    ("เปลา", MAI_EK),
];

/// A word ready to be read: its characters without tone marks, and the tone mark that was
/// written after each one.
struct Word {
    s: Vec<char>,
    tone: Vec<Option<char>>,
}

/// One step of a path: the syllables read from `s[start..end]`.
struct Edge {
    end: usize,
    syls: [Syl; 3],
    /// What sets the tone of each syllable in `syls`.
    keys: [Key; 3],
    len: usize,
    cost: i32,
}

/// What the spelling says about the tone of one syllable read. The tone itself is worked out
/// once the whole path is known (`tones`), because a syllable read with an unwritten a may
/// set the class of the next one (ขนม), and the two may come from different edges.
#[derive(Clone, Copy)]
struct Key {
    /// The class of the consonant that sets the tone.
    class: Class,
    mark: Option<char>,
    /// The vowel is written with ◌ะ, which makes even a diphthong short.
    sara_a: bool,
    /// A high or mid consonant read with an unwritten a, which may set the class of a
    /// syllable that `takes` it right after.
    gives: bool,
    /// The syllable opens with one sonorant letter and no tone-setting letter of its own, so it
    /// takes the class of a high consonant that `gives` it.
    takes: bool,
    /// It also takes the class of a mid consonant. Not before a short i or u: Indic words
    /// like อนุญาต, จริยา and กนิษฐ์ keep the low class (a-nu, ja-ri) far more often than
    /// they carry it, while native ตลาด, อร่อย, จรวด carry it. A tone mark shows the word is
    /// native, since Indic words carry none, so a marked syllable takes it even then (องุ่น,
    /// ตลิ่ง).
    takes_mid: bool,
    /// The tone of a word said otherwise than written, known here by its spelling.
    fixed: Option<Tone>,
}

impl Key {
    const fn of(class: Class) -> Key {
        Key {
            class,
            mark: None,
            sara_a: false,
            gives: false,
            takes: false,
            takes_mid: false,
            fixed: None,
        }
    }

    /// The key of a consonant read with an unwritten a.
    fn bare(c: char) -> Key {
        let class = chars::class(c);
        Key {
            gives: class != Class::Low,
            ..Key::of(class)
        }
    }
}

/// One way to read the consonants that open a syllable.
struct OnsetAlt {
    /// Position after the onset letters.
    end: usize,
    /// A leading consonant said with its own short a before the syllable (เสมอ sa-moe).
    lead: Option<Syl>,
    onset: Onset,
    glide: Glide,
    cost: i32,
}

/// One way to end a syllable after its vowel.
struct FinalAlt {
    /// Position after everything the syllable uses.
    end: usize,
    coda: Coda,
    /// True when no vowel was written and the final is ร: the vowel is ɔː, not o.
    oo_before_ro: bool,
    cost: i32,
    /// The final letter, when it may also start a linking syllable (ผล-ละ-ไม้).
    link: Option<char>,
}

/// A reading under construction: total cost and syllables from some position to the end,
/// with what sets the tone of each.
#[derive(Clone)]
struct Path {
    cost: i32,
    syls: Vec<Syl>,
    keys: Vec<Key>,
}

/// Reads `word`, returning at most `k` readings, cheapest first.
pub(super) fn read(word: &str, k: usize) -> Vec<Reading> {
    search(word, k)
        .into_iter()
        .map(|(path, penalty)| Reading {
            syls: path.syls,
            penalty,
        })
        .collect()
}

/// Reads `word` as `read` does, with the tone of each syllable of each reading.
pub(super) fn read_toned(word: &str, k: usize) -> Vec<(Reading, Vec<Tone>)> {
    search(word, k)
        .into_iter()
        .map(|(path, penalty)| {
            let tones = tones(&path.syls, &path.keys);
            let reading = Reading {
                syls: path.syls,
                penalty,
            };
            (reading, tones)
        })
        .collect()
}

/// The tone of each syllable of a path. A syllable that `takes` a class gets the class of the
/// one before when that one `gives` it: ขนม is kha-nom with nom rising, as if written ขะหนม.
fn tones(syls: &[Syl], keys: &[Key]) -> Vec<Tone> {
    let mut out = Vec::with_capacity(syls.len());
    for (i, (&syl, key)) in syls.iter().zip(keys).enumerate() {
        let before = i.checked_sub(1).map(|b| keys[b]);
        let class = match before {
            Some(b) if b.gives && b.class == Class::High && key.takes => b.class,
            Some(b) if b.gives && b.class == Class::Mid && key.takes_mid => b.class,
            _ => key.class,
        };
        let life = tone::life(syl, key.sara_a, false);
        out.push(
            key.fixed
                .unwrap_or_else(|| tone::by_rule(class, key.mark, life)),
        );
    }
    out
}

/// The `k` cheapest paths for `word`, each with its penalty.
fn search(word: &str, k: usize) -> Vec<(Path, f32)> {
    let k = k.min(MAX_READINGS);
    let Some(word) = Word::new(word) else {
        return Vec::new();
    };
    if k == 0 {
        return Vec::new();
    }
    let n = word.s.len();
    let mut best: Vec<Vec<Path>> = vec![Vec::new(); n + 1];
    best[n].push(Path {
        cost: 0,
        syls: Vec::new(),
        keys: Vec::new(),
    });
    let mut edges = Vec::new();
    let mut scratch = Scratch::default();
    for i in (0..n).rev() {
        edges.clear();
        word.edges_at(i, &mut edges, &mut scratch);
        best[i] = k_best(&edges, &best, k);
    }
    let Some(cheapest) = best[0].first().map(|path| path.cost) else {
        return Vec::new();
    };
    best.swap_remove(0)
        .into_iter()
        .map(|path| {
            let penalty = (path.cost - cheapest) as f32 / 100.0;
            (path, penalty)
        })
        .collect()
}

/// The `k` cheapest distinct readings that start with one of `edges`. Ties go to the reading
/// with fewer syllables, then to the edge listed first.
fn k_best(edges: &[Edge], best: &[Vec<Path>], k: usize) -> Vec<Path> {
    let mut ranked: Vec<(i32, usize, usize, usize)> = Vec::new();
    for (e, edge) in edges.iter().enumerate() {
        for (r, rest) in best[edge.end].iter().enumerate() {
            ranked.push((edge.cost + rest.cost, edge.len + rest.syls.len(), e, r));
        }
    }
    ranked.sort();
    let mut out: Vec<Path> = Vec::with_capacity(k);
    for (cost, len, e, r) in ranked {
        let edge = &edges[e];
        let rest = &best[edge.end][r].syls;
        let rest_keys = &best[edge.end][r].keys;
        let same = |path: &Path| {
            path.syls.len() == len
                && path.syls[..edge.len] == edge.syls[..edge.len]
                && path.syls[edge.len..] == rest[..]
        };
        if out.iter().any(same) {
            continue;
        }
        let mut syls = Vec::with_capacity(len);
        syls.extend_from_slice(&edge.syls[..edge.len]);
        syls.extend_from_slice(rest);
        let mut keys = Vec::with_capacity(len);
        keys.extend_from_slice(&edge.keys[..edge.len]);
        keys.extend_from_slice(rest_keys);
        out.push(Path { cost, syls, keys });
        if out.len() == k {
            break;
        }
    }
    out
}

/// Buffers reused across positions.
#[derive(Default)]
struct Scratch {
    onsets: Vec<OnsetAlt>,
    rimes: Vec<Rime>,
    finals: Vec<FinalAlt>,
}

/// A consonant with its unwritten short a, as an open syllable.
fn short_a(onset: Onset) -> Syl {
    Syl::new(onset, Glide::None, Vowel::A, false, Coda::None)
}

/// What a final said again as a syllable of its own costs. ราชการ, วัฒนธรรม, ศาสนา: after
/// some letters it is the usual reading.
fn linking(f: char) -> i32 {
    match f {
        'ช' | 'ฒ' => LINKING - 135,
        'ศ' => LINKING - 125,
        'ล' => LINKING - 100,
        'ษ' => LINKING - 60,
        _ => LINKING,
    }
}

/// How much likelier or less likely a letter is to be a final before the end of a word.
fn mid_word_final(f: char) -> i32 {
    match f {
        'ข' | 'ค' | 'จ' | 'ช' | 'ฐ' | 'ต' | 'ถ' | 'ธ' | 'ป' | 'พ' | 'ศ' | 'ษ' | 'ส' => {
            8
        }
        'ง' | 'ม' => -6,
        'ด' => -4,
        _ => 0,
    }
}

/// True when a long e, ɛ or ɔ before a final is said short because of the tone mark on the
/// syllable: เล่น แข่ง ท่อง with mai ek, เต้น with mai tho, ต้อง after a mid or high
/// consonant, and loans marked with mai tri or mai chattawa (เก๊ก ก๊อก).
fn is_shortened(vowel: Vowel, mark: Option<char>, coda: Coda, low_class: bool) -> bool {
    let sonorant = !matches!(coda, Coda::None | Coda::K | Coda::T | Coda::P);
    match (mark, vowel) {
        (Some(MAI_EK), Vowel::E | Vowel::Ae | Vowel::Oo) => sonorant,
        (Some(MAI_THO), Vowel::E) => sonorant,
        (Some(MAI_THO), Vowel::Oo) => sonorant && !low_class,
        (Some(MAI_TRI | MAI_CHATTAWA), Vowel::E | Vowel::Oo) => coda != Coda::None,
        _ => false,
    }
}

/// True for the clusters native Thai words begin with.
fn is_native_cluster(c: char, d: char) -> bool {
    matches!(
        (c, d),
        ('ก' | 'ข' | 'ค', 'ร' | 'ล' | 'ว') | ('ต', 'ร') | ('ป' | 'พ', 'ร' | 'ล') | ('ผ', 'ล')
    )
}

/// True for the clusters only loan words begin with. ทร is here because in native words it
/// is read s.
fn is_loan_cluster(c: char, d: char) -> bool {
    matches!((c, d), ('บ' | 'ฟ', 'ร' | 'ล') | ('ด', 'ร') | ('ท', 'ร'))
}

fn is_cluster(c: char, d: char) -> bool {
    is_native_cluster(c, d) || is_loan_cluster(c, d)
}

/// Silent letter groups under one thanthakhat that span more than one consonant.
const SILENT_GROUPS: &[&str] = &[
    "ทร์",
    "ตร์",
    "ดร์",
    "ธร์",
    "ษณ์",
    "ริย์",
    "รย์",
    "ษมณ์",
    "ษม์",
    "ทย์",
    "ชญ์",
    "ทน์",
    "วน์",
    "นต์",
    "จน์",
    "นด์",
];

impl Word {
    /// Strips zero-width characters, repairs two common mis-typings (เเ for แ, ◌ํา for ◌ำ),
    /// and lifts tone marks out of the character sequence. `None` if anything but Thai
    /// letters and vowel signs is left, or the word is too long.
    fn new(word: &str) -> Option<Word> {
        let mut s: Vec<char> = Vec::new();
        let mut tone: Vec<Option<char>> = Vec::new();
        for c in word.chars() {
            if matches!(c, '\u{200B}'..='\u{200D}') {
                continue;
            }
            if is_tone_mark(c) {
                // A tone mark belongs to the consonant or vowel sign before it; a stray one
                // says nothing about the sounds.
                if let Some(last) = tone.last_mut()
                    && s.last()
                        .is_some_and(|&p| is_consonant(p) || is_vowel_mark(p) || p == NIKHAHIT)
                {
                    *last = Some(c);
                }
                continue;
            }
            let c = match (s.last(), c) {
                (Some('เ'), 'เ') => {
                    s.pop();
                    tone.pop();
                    'แ'
                }
                (Some(&NIKHAHIT), 'า') => {
                    s.pop();
                    let carried = tone.pop().flatten();
                    if let (Some(last), Some(_)) = (tone.last_mut(), carried) {
                        *last = carried;
                    }
                    'ำ'
                }
                _ => c,
            };
            let known = is_consonant(c)
                || is_pre_vowel(c)
                || is_vowel_mark(c)
                || is_post_vowel(c)
                || matches!(c, 'ฤ' | 'ฦ' | 'ๅ' | THANTHAKHAT | NIKHAHIT);
            if !known || s.len() == MAX_CHARS {
                return None;
            }
            s.push(c);
            tone.push(None);
        }
        // A nikhahit that did not join a following า has no reading here.
        if s.is_empty() || s.contains(&NIKHAHIT) {
            return None;
        }
        // A tone mark typed before the vowel sign it should follow: move it after.
        for i in 1..s.len() {
            if is_vowel_mark(s[i]) && tone[i].is_none() && is_consonant(s[i - 1]) {
                tone[i] = tone[i - 1].take();
            }
        }
        Some(Word { s, tone })
    }

    fn at(&self, i: usize) -> Option<char> {
        self.s.get(i).copied()
    }

    fn starts_with(&self, i: usize, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, c)| self.at(i + offset) == Some(c))
    }

    fn has_tone(&self, i: usize) -> bool {
        self.tone.get(i).is_some_and(Option::is_some)
    }

    /// True when the consonant at `i` has nothing of its own written on or after it, so it
    /// may be a final or stand bare.
    fn is_plain(&self, i: usize) -> bool {
        !self.has_tone(i) && !self.at(i + 1).is_some_and(attaches_to_consonant)
    }

    /// A silent group at `k`: one consonant, which may carry ◌ิ or ◌ุ, under a thanthakhat,
    /// or one of `SILENT_GROUPS`. Gives its end and its cost.
    fn silent_group(&self, k: usize) -> Option<(usize, i32)> {
        if self.at(k).is_some_and(is_consonant) {
            let mut j = k + 1;
            if matches!(self.at(j), Some('ิ' | 'ุ')) {
                j += 1;
            }
            if self.at(j) == Some(THANTHAKHAT) {
                return Some((j + 1, SILENT_GROUP_LETTER));
            }
        }
        SILENT_GROUPS
            .iter()
            .find(|group| self.starts_with(k, group))
            .map(|group| (k + group.chars().count(), 2 * SILENT_GROUP_LETTER))
    }

    /// Lists the readings of the onset at `i`, which follows the pre-vowel `pre` if any.
    fn onsets(&self, i: usize, pre: Option<char>, out: &mut Vec<OnsetAlt>) {
        out.clear();
        let Some(c) = self.at(i).filter(|&c| is_consonant(c)) else {
            return;
        };
        let Some(mut sound) = chars::onset(c) else {
            return;
        };
        let mut add = |end, lead, onset, glide, cost| {
            out.push(OnsetAlt {
                end,
                lead,
                onset,
                glide,
                cost,
            })
        };
        // ฑ after ณ is d in บัณฑิต and a few more, th in มณฑล: offer both, d first before ◌ิ.
        let before = i.checked_sub(1 + usize::from(pre.is_some()));
        if c == 'ฑ' && before.and_then(|b| self.at(b)) == Some('ณ') {
            if self.at(i + 1) == Some('ิ') {
                sound = Onset::D;
                add(i + 1, None, Onset::Th, Glide::None, 20);
            } else {
                add(i + 1, None, Onset::D, Glide::None, 20);
            }
        }
        add(i + 1, None, sound, Glide::None, 0);
        let Some(d) = self.at(i + 1).filter(|&d| is_consonant(d)) else {
            return;
        };
        if self.has_tone(i) {
            return;
        }
        let Some(second) = chars::onset(d) else {
            return;
        };
        if c == 'ห' && takes_leading_ho(d) {
            let cost = if d == 'ล' && pre.is_some() { -5 } else { 0 };
            add(i + 2, None, second, Glide::None, cost);
        } else if c == 'อ' && d == 'ย' && pre.is_none() && self.is_o_nam_yo(i) {
            add(i + 2, None, Onset::Y, Glide::None, -50);
        } else if c == 'จ' && d == 'ร' {
            if self.starts_with(i, "จริง") {
                add(i + 2, None, Onset::C, Glide::None, -20);
            }
        } else if matches!(c, 'ศ' | 'ส' | 'ซ') && d == 'ร' {
            let cost = if pre.is_some() { -30 } else { 0 };
            add(i + 2, None, Onset::S, Glide::None, cost);
        }
        let so = c == 'ท' && d == 'ร' && self.tho_ro_is_so(i, pre);
        if c == 'ท' && d == 'ร' {
            add(
                i + 2,
                None,
                Onset::S,
                Glide::None,
                if so { 0 } else { THO_RO_AS_SO },
            );
        }
        if is_cluster(c, d)
            && let Some(glide) = chars::glide(d)
        {
            let cost = match (c, is_loan_cluster(c, d)) {
                ('ท', _) if so => LOAN_CLUSTER,
                ('ท', _) => THO_RO_CLUSTER,
                // เบรก แฟลต: a vowel written before the pair already marks a loan word.
                (_, true) if pre.is_none() => LOAN_CLUSTER,
                _ => 0,
            };
            add(i + 2, None, sound, glide, cost);
        }
        // เมล็ด แมลง: the one sonorant that leads, and only before ล.
        let may_lead = (!is_sonorant(c) && c != 'ห') || (c == 'ม' && d == 'ล');
        if pre.is_some_and(|p| p != 'ใ') && may_lead && !is_native_cluster(c, d) {
            let cost = match (chars::class(c), is_sonorant(d)) {
                _ if c == 'อ' => 100,
                _ if c == 'ม' => 0,
                (Class::High, true) => -5,
                (Class::High, false) => 10,
                (Class::Mid, true) => 20,
                (Class::Mid, false) => 60,
                (Class::Low, _) => 70,
            };
            let lead = Some(short_a(sound));
            add(i + 2, lead, second, Glide::None, cost);
            if d == 'ห'
                && let Some(third) = self.at(i + 2).filter(|&t| takes_leading_ho(t))
                && let Some(onset) = chars::onset(third)
            {
                add(i + 3, lead, onset, Glide::None, cost);
            }
        }
    }

    /// True at the ท of the native words where ทร is read s: ทราบ ทราม ทราย ทรง ทรวง ทรวด
    /// ทรัพย์ ทรุด เทริด แทรก โทรม ไทร, and อินทรี นนทรี มัทรี อินทรีย์ ฉะเชิงเทรา.
    fn tho_ro_is_so(&self, i: usize, pre: Option<char>) -> bool {
        let rest = i + 2;
        let n = self.s.len();
        let then = |text: &str| self.starts_with(rest, text);
        let closed_by = |text: &str| then(text) && self.is_plain(rest);
        match pre {
            None => {
                ["าบ", "าม", "าย", "วง", "วด", "ัพ", "ุด", "ีย์"]
                    .iter()
                    .any(|text| then(text))
                    || closed_by("ง")
                    || (then("ี") && rest + 1 == n)
            }
            Some('เ') => then("ิด") || (then("า") && rest + 1 == n),
            Some('แ') => closed_by("ก"),
            Some('โ') => closed_by("ม"),
            Some('ไ') => true,
            _ => false,
        }
    }

    /// True at the อ of อยู่ อย่า อย่าง อยาก, the four words where อ only sets the tone of ย.
    fn is_o_nam_yo(&self, i: usize) -> bool {
        let ek = |at: usize| self.tone.get(at).copied().flatten() == Some(MAI_EK);
        (self.starts_with(i, "อยู") && ek(i + 2))
            || (self.starts_with(i, "อยา") && ek(i + 1))
            || (self.starts_with(i, "อยาก") && !self.has_tone(i + 1))
    }

    /// Lists the ways to end a syllable whose written vowel is `rime`.
    fn finals(&self, rime: &Rime, written_vowel: bool, out: &mut Vec<FinalAlt>) {
        out.clear();
        let n = self.s.len();
        let k = rime.end;
        let after_han_akat = k > 0 && self.s[k - 1] == 'ั';
        let pre_tho = k >= 2 && self.s[k - 1] == 'ท' && self.s[k - 2] == 'โ';
        let mut starts = [(k, 0), (k, 0)];
        let mut count = 1;
        if let Some((end, cost)) = self.silent_group(k) {
            starts[1] = (end, cost);
            count = 2;
        }
        for &(st, base) in &starts[..count] {
            let mut add = |end, coda, cost, link| {
                out.push(FinalAlt {
                    end,
                    coda,
                    oo_before_ro: false,
                    cost,
                    link,
                })
            };
            match rime.finals {
                Finals::Never => {
                    add(st, Coda::None, base, None);
                    continue;
                }
                Finals::Optional => {
                    let short_close = written_vowel
                        && !rime.long
                        && matches!(rime.vowel, Vowel::I | Vowel::U | Vowel::Ue);
                    let before_consonant = self.at(st).is_some_and(is_consonant);
                    let cost = if short_close && before_consonant {
                        5
                    } else {
                        0
                    };
                    add(st, Coda::None, base + cost, None);
                }
                Finals::RoHan => add(st, Coda::N, base, None),
                Finals::Required | Finals::Unwritten => {}
            }
            // สามารถ สารท: after า, a ร before a final ถ or ท at the end of a word is silent.
            if written_vowel
                && rime.vowel == Vowel::A
                && rime.long
                && self.at(st) == Some('ร')
                && matches!(self.at(st + 1), Some('ถ' | 'ท'))
                && st + 2 == n
            {
                add(n, Coda::T, base + 30, None);
            }
            // พรหม พราหมณ์: a silent ห before the final ม.
            if self.at(st) == Some('ห')
                && self.at(st + 1) == Some('ม')
                && self.is_plain(st + 1)
                && !self.has_tone(st)
            {
                add(st + 2, Coda::M, base + 20, None);
                if let Some((end, cost)) = self.silent_group(st + 2) {
                    add(end, Coda::M, base + 20 + cost, None);
                }
            }
            let Some(f) = self.at(st) else { continue };
            let Some(coda) = chars::coda(f) else { continue };
            if rime.not_after.contains(&f) {
                continue;
            }
            let e = st + 1;
            let unwritten = rime.finals == Finals::Unwritten;
            if !self.is_plain(st) {
                // ชาติ เหตุ ภูมิ สมบัติ: a final ต or ม whose own ◌ิ or ◌ุ is not said.
                let silent_vowel = matches!(self.at(e), Some('ิ' | 'ุ'))
                    && !self.has_tone(st)
                    && matches!(f, 'ต' | 'ม' | 'ธ' | 'ฒ' | 'ฏ' | 'ฎ' | 'ณ' | 'ด')
                    && !unwritten
                    && !self.has_tone(e)
                    && !self.at(e + 1).is_some_and(attaches_to_consonant);
                if silent_vowel {
                    let usual = (written_vowel
                        && rime.long
                        && matches!(rime.vowel, Vowel::A | Vowel::U | Vowel::E | Vowel::O))
                        || (written_vowel && rime.vowel == Vowel::Ia)
                        || after_han_akat
                        || rime.finals == Finals::RoHan;
                    let cost = match (usual, matches!(f, 'ต' | 'ม')) {
                        (true, true) => -10,
                        (true, false) => 30,
                        (false, _) => 70,
                    };
                    let mid_word = if e + 1 == n { 0 } else { 15 };
                    add(e + 1, coda, base + cost + mid_word, None);
                }
                // อัฐิ at-thi, ธรรมะ tham-ma, อรรถา at-tha: after a vowel that needs a final,
                // a consonant with its own vowel closes this syllable and opens the next.
                let own_vowel = !self.has_tone(st)
                    && self
                        .at(e)
                        .is_some_and(|c| is_vowel_mark(c) || is_post_vowel(c));
                if own_vowel && after_han_akat {
                    add(st, coda, base + 20, None);
                }
                if own_vowel && rime.finals == Finals::RoHan && matches!(f, 'ม' | 'ถ' | 'ก') {
                    add(st, coda, base - 10, None);
                }
                if own_vowel && rime.finals == Finals::Optional && !rime.long {
                    let stop = matches!(f, 'ต' | 'ฐ' | 'ฒ' | 'ท' | 'ธ' | 'ถ' | 'ฏ' | 'ฎ');
                    let cost = if stop && self.at(e) == Some('ิ') {
                        20
                    } else {
                        200
                    };
                    add(st, coda, base + cost, None);
                }
                continue;
            }
            if unwritten && f == 'ร' {
                // กร พร นคร, and with a silent tail อุปกรณ์ อุทธรณ์.
                let tail = self.silent_group(e);
                let ends = [Some((e, 0)), tail];
                for (end, cost) in ends.into_iter().flatten() {
                    out.push(FinalAlt {
                        end,
                        coda: Coda::N,
                        oo_before_ro: true,
                        cost: base + cost,
                        link: None,
                    });
                }
                continue;
            }
            // ข้อความ is kho-khwam, not khok-wam: a letter that could open a cluster with the
            // next one, or close one with the one before, is a slightly worse final.
            let mut tie = 0;
            if st > 0 && matches!(f, 'ร' | 'ล' | 'ว') && is_cluster(self.s[st - 1], f) {
                tie += 3;
            }
            if let Some(next) = self.at(e)
                && ((is_native_cluster(f, next)) || (f, next) == ('ส', 'ร'))
            {
                tie += 3;
                let short_open = !unwritten
                    && !rime.long
                    && !rime.vowel.is_diphthong()
                    && rime.finals != Finals::Required;
                tie += match (f, next) {
                    ('ก', 'ร') if short_open => 10,
                    ('ก', 'ร' | 'ล') if unwritten => -10,
                    _ => 0,
                };
            }
            // การบ้าน สารคดี มารดา: only after these onsets is ◌าร often a whole syllable
            // inside a word.
            if f == 'ร' && e < n && written_vowel && !unwritten && rime.finals != Finals::RoHan {
                let free = if rime.vowel == Vowel::A && rime.long && k >= 2 {
                    matches!(self.s[k - 2], 'ก' | 'ค' | 'ม' | 'ส' | 'ห')
                } else {
                    after_han_akat
                };
                if !free {
                    tie += FINAL_RO_MID_WORD;
                }
            }
            // ชีวิต เทวดา: inside a word a ว after ◌ี or เ◌ usually opens the next syllable.
            if f == 'ว' && e < n && rime.long && matches!(rime.vowel, Vowel::I | Vowel::E) {
                tie += 110;
            }
            if e < n {
                tie += mid_word_final(f);
            }
            if f == 'ร' && pre_tho {
                tie += 50;
            }
            add(e, coda, base + tie, Some(f));
            if let Some((end, cost)) = self.silent_group(e) {
                add(end, coda, base + cost, None);
            }
            // จักร บัตร เพชร สมุทร: a silent ร after the final.
            let ro_may_be_silent = self.at(e) == Some('ร')
                && matches!(f, 'ก' | 'ค' | 'ต' | 'ท' | 'ช' | 'ด' | 'ภ')
                && !unwritten
                && (!matches!(f, 'ก' | 'ค') || after_han_akat);
            if ro_may_be_silent {
                let after_ro = self.at(e + 1);
                let ro_is_plain = self.is_plain(e);
                if ro_is_plain {
                    let cost = if e + 1 == n {
                        SILENT_RO_AT_END
                    } else {
                        SILENT_RO
                    };
                    add(e + 1, coda, base + cost, None);
                }
                // อัตรา มาตรา ศัตรู: the stop is both this final and the next onset.
                let vowel_follows = !self.has_tone(e)
                    && after_ro.is_some_and(|c| is_vowel_mark(c) || is_post_vowel(c));
                let so = f == 'ท' && self.tho_ro_is_so(st, None);
                let shared = if so || self.starts_with(e, "ริย์") {
                    None
                } else if vowel_follows && matches!(f, 'ต' | 'ท') {
                    let long = rime.long || rime.vowel.is_diphthong();
                    Some(if long { 0 } else { -30 })
                } else if vowel_follows && !rime.long {
                    Some(20)
                } else if matches!(f, 'ต' | 'ท' | 'ก') {
                    Some(SHARED_STOP)
                } else {
                    None
                };
                if let Some(cost) = shared {
                    add(st, coda, base + cost, None);
                }
            }
        }
    }

    /// Lists every way to read one written syllable starting at `i`.
    fn edges_at(&self, i: usize, out: &mut Vec<Edge>, scratch: &mut Scratch) {
        let n = self.s.len();
        let c = self.s[i];
        let pre = Some(c).filter(|&c| is_pre_vowel(c));
        if pre.is_none() {
            if matches!(c, 'ฤ' | 'ฦ')
                || (is_consonant(c) && self.at(i + 1) == Some('ฤ') && !self.has_tone(i))
            {
                self.ro_rue_edges(i, out, scratch);
                return;
            }
            if !is_consonant(c) {
                return;
            }
        }
        // A consonant letter on its own is named with ɔː: ก is kɔː.
        if n == 1
            && let Some(sound) = chars::onset(c)
        {
            let syl = Syl::new(sound, Glide::None, Vowel::Oo, true, Coda::None);
            // บ่ is a letter with a tone mark, said low.
            let key = Key {
                mark: self.tone[0],
                ..Key::of(chars::class(c))
            };
            out.push(Edge {
                end: 1,
                syls: [syl; 3],
                keys: [key; 3],
                len: 1,
                cost: 0,
            });
        }
        // การอธิบาย ความอดทน: the noun prefixes การ and ความ before อ are whole syllables.
        if i == 0 {
            for (prefix, onset, glide, coda) in [
                ("การอ", Onset::K, Glide::None, Coda::N),
                ("ความอ", Onset::Kh, Glide::W, Coda::M),
            ] {
                if self.starts_with(0, prefix) {
                    let syl = Syl::new(onset, glide, Vowel::A, true, coda);
                    out.push(Edge {
                        end: prefix.chars().count() - 1,
                        syls: [syl; 3],
                        keys: [Key::of(chars::class(c)); 3],
                        len: 1,
                        cost: NOUN_PREFIX,
                    });
                }
            }
        }
        // อุปกรณ์ ปริมาณ เอกชน: prefixes read u-pa, pa-ri and ek-ka.
        if i == 0 {
            let u = Syl::new(Onset::None, Glide::None, Vowel::U, false, Coda::None);
            let ri = Syl::new(Onset::R, Glide::None, Vowel::I, false, Coda::None);
            let ek = Syl::new(Onset::None, Glide::None, Vowel::E, true, Coda::K);
            let mid = Key::of(Class::Mid);
            let low = Key::of(Class::Low);
            for (prefix, syls, keys) in [
                ("อุป", [u, short_a(Onset::P), u], [mid; 3]),
                ("ปริ", [short_a(Onset::P), ri, ri], [mid, low, low]),
                ("เอก", [ek, short_a(Onset::K), ek], [mid; 3]),
            ] {
                let end = prefix.chars().count();
                if self.starts_with(0, prefix)
                    && !self.has_tone(end - 1)
                    && self
                        .at(end)
                        .is_some_and(|d| is_consonant(d) || is_pre_vowel(d))
                {
                    out.push(Edge {
                        end,
                        syls,
                        keys,
                        len: 2,
                        cost: INDIC_PREFIX,
                    });
                }
            }
        }
        // โทรศัพท์ โทรทัศน์ โทรเลข: the prefix โทร- is tho-ra.
        if i == 0
            && self.starts_with(0, "โทร")
            && self.is_plain(2)
            && !self.tho_ro_is_so(1, pre)
            && self
                .at(3)
                .is_some_and(|d| is_consonant(d) || is_pre_vowel(d))
        {
            let tho = Syl::new(Onset::Th, Glide::None, Vowel::O, true, Coda::None);
            out.push(Edge {
                end: 3,
                syls: [tho, short_a(Onset::R), tho],
                keys: [Key::of(Class::Low); 3],
                len: 2,
                cost: 0,
            });
        }
        // ก็, the one word whose only vowel sign is mai taikhu. It is said falling, as if
        // written ก้อ.
        if c == 'ก' && self.at(i + 1) == Some(MAI_TAIKHU) && self.at(i + 2) != Some('อ') {
            let syl = Syl::new(Onset::K, Glide::None, Vowel::Oo, true, Coda::None);
            let key = Key {
                fixed: Some(Tone::Falling),
                ..Key::of(Class::Mid)
            };
            out.push(Edge {
                end: i + 2,
                syls: [syl; 3],
                keys: [key; 3],
                len: 1,
                cost: 0,
            });
        }
        let j = i + usize::from(pre.is_some());
        let Scratch {
            onsets,
            rimes: frames,
            finals,
        } = scratch;
        self.onsets(j, pre, onsets);
        for onset in onsets.iter() {
            rimes(&self.s, onset.end, pre, frames);
            for rime in frames.iter() {
                if !self.frame_is_unbroken(onset.end, rime) {
                    continue;
                }
                let unwritten = rime.finals == Finals::Unwritten;
                // Cว with a final is always C + ua (ควร, สวน), never a cluster with o.
                if unwritten && onset.glide == Glide::W && onset.lead.is_none() {
                    continue;
                }
                self.finals(rime, true, finals);
                for fin in finals.iter() {
                    let needs_final = matches!(rime.finals, Finals::Required | Finals::Unwritten);
                    if needs_final && fin.coda == Coda::None {
                        continue;
                    }
                    // แสน is not sa-nae: a leading consonant needs more than a bare open rime,
                    // unless the second consonant has a tone mark (เสน่ห์ sa-ne).
                    let bare_open = fin.end == onset.end
                        && rime.finals == Finals::Optional
                        && !self.has_tone(onset.end - 1);
                    if onset.lead.is_some() && bare_open {
                        continue;
                    }
                    let mut cost = onset.cost + fin.cost;
                    // เฉลิม เสมอ: a leading consonant is likelier before a vowel sign above
                    // or below the next one, and before เ◌อ.
                    if onset.lead.is_some() {
                        if self.at(onset.end).is_some_and(is_vowel_mark) {
                            cost -= 20;
                        } else if pre == Some('เ')
                            && rime.end == onset.end + 1
                            && self.at(onset.end) == Some('อ')
                        {
                            cost -= 40;
                        }
                        if fin.end < n {
                            cost += 30;
                        }
                    }
                    if unwritten && onset.onset == Onset::Ph && onset.glide == Glide::L {
                        cost += 10;
                    }
                    cost += match (unwritten, fin.end < n) {
                        (true, true) => UNWRITTEN_MID_WORD,
                        (true, false) => UNWRITTEN_AT_END,
                        (false, _) => rime.cost,
                    };
                    // ตร is nearly always a cluster and ทร s or a cluster; สร is often sɔːn.
                    if fin.oo_before_ro {
                        cost += match self.s[onset.end - 1] {
                            'ต' => 100,
                            'ท' => 20,
                            'ส' => -20,
                            _ => 0,
                        };
                    }
                    let (lead_key, key) = self.keys(j, onset, rime);
                    let syl = if fin.oo_before_ro {
                        Syl::new(onset.onset, onset.glide, Vowel::Oo, true, Coda::N)
                    } else {
                        let coda = if rime.coda != Coda::None {
                            rime.coda
                        } else {
                            fin.coda
                        };
                        // The tone mark sits on the last onset letter or on the vowel sign
                        // above or below it; the first onset letter decides the tone class.
                        let mark = self.tone[onset.end - 1].or_else(|| {
                            self.at(onset.end)
                                .filter(|&c| is_vowel_mark(c))
                                .and_then(|_| self.tone[onset.end])
                        });
                        let toned = if onset.lead.is_some() {
                            onset.end - 1
                        } else {
                            j
                        };
                        let low = chars::class(self.s[toned]) == Class::Low;
                        let long_a = onset.lead.is_none()
                            && rime.vowel == Vowel::A
                            && LONG_A.iter().any(|&(text, tone)| {
                                mark == Some(tone)
                                    && fin.end - i == text.chars().count()
                                    && self.starts_with(i, text)
                            });
                        let long =
                            (rime.long && !is_shortened(rime.vowel, mark, coda, low)) || long_a;
                        Syl::new(onset.onset, onset.glide, rime.vowel, long, coda)
                    };
                    let mut edge = Edge {
                        end: fin.end,
                        syls: [syl; 3],
                        keys: [key; 3],
                        len: 1,
                        cost,
                    };
                    if let Some(lead) = onset.lead {
                        edge.syls = [lead, syl, syl];
                        edge.keys = [lead_key, key, key];
                        edge.len = 2;
                    }
                    let link = fin.link.filter(|&f| {
                        !matches!(f, 'ย' | 'ว' | 'ง')
                            && self
                                .at(fin.end)
                                .is_some_and(|next| is_consonant(next) || is_pre_vowel(next))
                    });
                    let linked = link.and_then(|f| {
                        let mut linked = Edge {
                            end: edge.end,
                            syls: edge.syls,
                            keys: edge.keys,
                            len: edge.len + 1,
                            cost: cost + linking(f) + if unwritten { 20 } else { 0 },
                        };
                        linked.syls[edge.len] = short_a(chars::onset(f)?);
                        linked.keys[edge.len] = Key::of(chars::class(f));
                        Some(linked)
                    });
                    out.push(edge);
                    out.extend(linked);
                }
            }
        }
        if pre.is_none() {
            self.bare_edges(i, out);
        }
    }

    /// The tone keys of the syllable an onset alternative opens at `j`, and of the leading
    /// consonant said before it when there is one. The tone mark sits on the last onset
    /// letter or on the vowel sign above or below it.
    fn keys(&self, j: usize, onset: &OnsetAlt, rime: &Rime) -> (Key, Key) {
        let mark = self.tone[onset.end - 1].or_else(|| {
            self.at(onset.end)
                .filter(|&c| is_vowel_mark(c))
                .and_then(|_| self.tone[onset.end])
        });
        let sara_a = rime.end > 0 && self.s[rime.end - 1] == 'ะ';
        let short_i_or_u = matches!(self.at(onset.end), Some('ิ' | 'ุ'));
        let first = self.s[j];
        if onset.lead.is_some() {
            // เสมอ, แมลง, and เสหฺล- with a silent ห: the letter after the leading one, or
            // the ห, sets the class, unless the leading one gives it its own.
            let second = self.s[j + 1];
            let key = Key {
                mark,
                sara_a,
                takes: is_sonorant(second),
                takes_mid: is_sonorant(second) && (!short_i_or_u || mark.is_some()),
                ..Key::of(chars::class(second))
            };
            return (Key::bare(first), key);
        }
        // ฑ said d (บัณฑิต) is read as the mid ด it sounds like.
        let class = if first == 'ฑ' && onset.onset == Onset::D {
            Class::Mid
        } else {
            chars::class(first)
        };
        let takes = onset.end == j + 1 && is_sonorant(first);
        let key = Key {
            mark,
            sara_a,
            takes,
            takes_mid: takes && (!short_i_or_u || mark.is_some()),
            ..Key::of(class)
        };
        (key, key)
    }

    /// True when none of the letters a vowel frame is written with (the ย of เ◌ีย, the อ of
    /// ◌ือ) carries a tone mark: one that does starts a syllable of its own.
    fn frame_is_unbroken(&self, onset_end: usize, rime: &Rime) -> bool {
        let letters = onset_end + usize::from(self.at(onset_end).is_some_and(is_vowel_mark));
        (letters..rime.end).all(|at| !self.has_tone(at))
    }

    /// A consonant with no vowel sign, read with an unwritten vowel as an open syllable.
    fn bare_edges(&self, i: usize, out: &mut Vec<Edge>) {
        let n = self.s.len();
        let c = self.s[i];
        let Some(sound) = chars::onset(c) else { return };
        let next = self.at(i + 1);
        let mut add = |end, syl, key, cost| {
            out.push(Edge {
                end,
                syls: [syl; 3],
                keys: [key; 3],
                len: 1,
                cost,
            })
        };
        let plain = Key::of(chars::class(c));
        if self.has_tone(i) {
            // บ่, the one word written as a consonant and a tone mark.
            if c == 'บ' {
                let syl = Syl::new(Onset::B, Glide::None, Vowel::Oo, true, Coda::None);
                let key = Key {
                    mark: Some(MAI_EK),
                    ..plain
                };
                add(i + 1, syl, key, if i + 1 == n { 0 } else { 50 });
            }
            return;
        }
        let stands_bare = match next {
            None => true,
            Some(d) => is_consonant(d) || is_pre_vowel(d) || matches!(d, 'ฤ' | 'ฦ'),
        };
        if !stands_bare {
            return;
        }
        let at_end = if next.is_none() { BARE_AT_END } else { 0 };
        // มติ สติ คติ: before a last ติ the consonant takes its a and ติ is said in full.
        let before_ti = if self.starts_with(i + 1, "ติ") && i + 3 == n {
            -100
        } else {
            0
        };
        let by_letter = match c {
            'ฐ' | 'ท' | 'ส' => -6,
            'น' | 'บ' => 6,
            _ => 0,
        };
        let cost = BARE_A + by_letter + at_end + before_ti + i as i32;
        add(i + 1, short_a(sound), Key::bare(c), cost);
        if next == Some('ร') {
            let tho = if c == 'ท' { -30 } else { 0 };
            // จัก-กระ-ยาน, มาด-ตระ-ถาน: a bare cluster.
            let more = self
                .at(i + 2)
                .is_some_and(|d| is_consonant(d) || is_pre_vowel(d));
            if matches!(c, 'ก' | 'ต' | 'ท' | 'ป' | 'พ' | 'ค') && more {
                let syl = Syl::new(sound, Glide::R, Vowel::A, false, Coda::None);
                add(i + 2, syl, plain, BARE_CLUSTER + tho);
            }
            // บริษัท, กรณี, มรดก: an unwritten ɔː before ร.
            if matches!(
                c,
                'บ' | 'จ' | 'ธ' | 'ม' | 'ท' | 'ว' | 'ห' | 'อ' | 'น' | 'ก' | 'ส'
            ) {
                let syl = Syl::new(sound, Glide::None, Vowel::Oo, true, Coda::None);
                // บริษัท บริการ บรม: bo before ริ or a bare ร; บราซิล บรูไน are clusters.
                let prefix = c == 'บ'
                    && (self.at(i + 2) == Some('ิ') || self.at(i + 2).is_none_or(is_consonant));
                let cost = if prefix { 30 } else { BARE_OO_BEFORE_RO + tho };
                add(i + 1, syl, plain, cost);
            }
        }
        // อธิบดี บดินทร์ บพิตร: bo before the Indic endings.
        if c == 'บ'
            && ((self.starts_with(i + 1, "ดี") && i + 3 == n)
                || self.starts_with(i + 1, "ดินทร์")
                || self.starts_with(i + 1, "พิตร"))
        {
            let syl = Syl::new(sound, Glide::None, Vowel::Oo, true, Coda::None);
            add(i + 1, syl, plain, 30);
        }
    }

    /// Syllables written with ฤ, which is r and a vowel in one letter, alone or after a
    /// consonant that either clusters with it (พฤ phrue) or stands before it (คฤ kha-rue).
    fn ro_rue_edges(&self, i: usize, out: &mut Vec<Edge>, scratch: &mut Scratch) {
        let c = self.s[i];
        let before = Some(c).filter(|&c| !matches!(c, 'ฤ' | 'ฦ'));
        let after = i + 1 + usize::from(before.is_some());
        let own = if c == 'ฦ' { Onset::L } else { Onset::R };
        let alone = if i > 0 && is_consonant(self.s[i - 1]) && before.is_none() {
            30
        } else {
            0
        };
        let mut onsets: [(Onset, Glide, Option<Syl>, i32); 2] =
            [(own, Glide::None, None, alone); 2];
        let mut count = 1;
        if let Some(sound) = before.and_then(chars::onset) {
            count = 0;
            if matches!(c, 'ก' | 'ต' | 'ป' | 'ท' | 'พ') {
                onsets[count] = (sound, Glide::R, None, 0);
                count += 1;
            }
            onsets[count] = (Onset::R, Glide::None, Some(short_a(sound)), 60);
            count += 1;
        }
        // ฤ is a low ร; a consonant that clusters with it sets the tone itself, and one
        // said before it may give its class (สฤษดิ์ sa-rit).
        let mut add = |end, lead: Option<Syl>, syl: Syl, cost| {
            let key = match before {
                Some(b) if syl.glide() == Glide::R => Key::of(chars::class(b)),
                // An Indic short vowel: like นิ and นุ, it takes only a high class.
                _ => Key {
                    takes: true,
                    ..Key::of(Class::Low)
                },
            };
            let mut edge = Edge {
                end,
                syls: [syl; 3],
                keys: [key; 3],
                len: 1,
                cost,
            };
            if let (Some(lead), Some(b)) = (lead, before) {
                edge.syls[0] = lead;
                edge.keys[0] = Key::bare(b);
                edge.len = 2;
            }
            out.push(edge);
        };
        // ฤๅ is the long vowel; ฤา is the same thing typed with the ordinary า.
        if matches!(self.at(after), Some('ๅ' | 'า')) {
            for &(onset, glide, lead, cost) in &onsets[..count] {
                let syl = Syl::new(onset, glide, Vowel::Ue, true, Coda::None);
                add(after + 1, lead, syl, cost);
            }
            return;
        }
        // ฤกษ์ is roek, alone among ฤ words.
        if before.is_none() && self.starts_with(after, "กษ์") {
            let syl = Syl::new(own, Glide::None, Vowel::Oe, true, Coda::K);
            add(after + 3, None, syl, alone - 20);
        }
        // The vowel is i after ก ต ป ท ศ ส (อังกฤษ, ทฤษฎี) and in ฤทธิ์; elsewhere ɯ (พฤษภา, ฤดู).
        let i_first = match before {
            Some(c) => matches!(c, 'ก' | 'ต' | 'ป' | 'ท' | 'ศ' | 'ส'),
            None => self.starts_with(after, "ทธ"),
        };
        let vowels = if i_first {
            [(Vowel::I, 0), (Vowel::Ue, 30)]
        } else {
            [(Vowel::Ue, 0), (Vowel::I, 50)]
        };
        let rime = Rime {
            end: after,
            vowel: Vowel::Ue,
            long: false,
            coda: Coda::None,
            finals: Finals::Optional,
            not_after: &[],
            cost: 0,
        };
        self.finals(&rime, false, &mut scratch.finals);
        for &(onset, glide, lead, onset_cost) in &onsets[..count] {
            for (vowel, vowel_cost) in vowels {
                for fin in scratch.finals.iter() {
                    let syl = Syl::new(onset, glide, vowel, false, fin.coda);
                    add(fin.end, lead, syl, onset_cost + vowel_cost + fin.cost);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phon::show;

    fn say(word: &str) -> String {
        read(word, 1)
            .first()
            .map(|reading| show(&reading.syls))
            .unwrap_or_default()
    }

    fn offers(word: &str, k: usize, reading: &str) -> bool {
        read(word, k).iter().any(|r| show(&r.syls) == reading)
    }

    fn all(pairs: &[(&str, &str)]) {
        for &(word, reading) in pairs {
            assert_eq!(say(word), reading, "{word}");
        }
    }

    #[test]
    fn written_vowels() {
        all(&[
            ("กิน", "kin"),
            ("ไข่", "kʰaj"),
            ("เจอ", "t͡ɕɤː"),
            ("เรียน", "rian"),
            ("เมือง", "mɯaŋ"),
            ("สวย", "suaj"),
            ("เกาะ", "kɔ"),
            ("เป็น", "pen"),
            ("แข็ง", "kʰɛŋ"),
            ("เดิน", "dɤːn"),
            ("เลย", "lɤːj"),
            ("เรา", "raw"),
            ("มือ", "mɯː"),
            ("หัว", "hua"),
            ("กลัว", "klua"),
            ("ผัวะ", "pʰua"),
            ("โต๊ะ", "to"),
            ("ไทย", "tʰaj"),
        ]);
    }

    #[test]
    fn unwritten_vowels() {
        all(&[
            ("คน", "kʰon"),
            ("นก", "nok"),
            ("กร", "kɔːn"),
            ("สนุก", "sa.nuk"),
            ("ถนน", "tʰa.non"),
            ("ตลาด", "ta.laːt"),
            ("สบาย", "sa.baːj"),
            ("ขนม", "kʰa.nom"),
            ("อนาคต", "ʔa.naː.kʰot"),
        ]);
    }

    #[test]
    fn clusters_and_silent_leading_letters() {
        all(&[
            ("ปลาย", "plaːj"),
            ("กว้าง", "kwaːŋ"),
            ("ใคร", "kʰraj"),
            ("หนัก", "nak"),
            ("หมา", "maː"),
            ("อยาก", "jaːk"),
            ("อย่า", "jaː"),
            ("อยู่", "juː"),
            ("จริง", "t͡ɕiŋ"),
            ("สร้าง", "saːŋ"),
        ]);
    }

    #[test]
    fn tho_ro_is_so_in_native_words_only() {
        all(&[
            ("ทราย", "saːj"),
            ("ทราบ", "saːp"),
            ("โทรม", "soːm"),
            ("โทรศัพท์", "tʰoː.ra.sap"),
            ("นิทรา", "nit.tʰraː"),
        ]);
    }

    #[test]
    fn leading_consonant_before_a_written_vowel() {
        all(&[
            ("เสมอ", "sa.mɤː"),
            ("แสดง", "sa.dɛːŋ"),
            ("เฉลย", "t͡ɕʰa.lɤːj"),
            ("แมลง", "ma.lɛːŋ"),
            ("เสน่ห์", "sa.neː"),
        ]);
    }

    #[test]
    fn letters_silenced_by_thanthakhat() {
        all(&[
            ("จันทร์", "t͡ɕan"),
            ("ศักดิ์", "sak"),
            ("สัตว์", "sat"),
            ("กษัตริย์", "ka.sat"),
            ("รถยนต์", "rot.jon"),
            ("อุทธรณ์", "ʔut.tʰɔːn"),
            ("สมบูรณ์", "som.buːn"),
            ("อุปกรณ์", "ʔu.pa.kɔːn"),
        ]);
    }

    #[test]
    fn silent_vowels_and_silent_ro() {
        all(&[
            ("ชาติ", "t͡ɕʰaːt"),
            ("เหตุ", "heːt"),
            ("ภูมิ", "pʰuːm"),
            ("ญาติ", "jaːt"),
            ("สมัคร", "sa.mak"),
            ("บัตร", "bat"),
            ("สามารถ", "saː.maːt"),
            ("พรหม", "pʰrom"),
        ]);
    }

    #[test]
    fn ro_han() {
        all(&[
            ("กรรม", "kam"),
            ("สวรรค์", "sa.wan"),
            ("พรรค", "pʰak"),
            ("บรรทัด", "ban.tʰat"),
            ("ธรรมะ", "tʰam.ma"),
        ]);
    }

    #[test]
    fn ro_rue() {
        all(&[
            ("อังกฤษ", "ʔaŋ.krit"),
            ("ฤดู", "rɯ.duː"),
            ("ฤกษ์", "rɤːk"),
            ("ฤทธิ์", "rit"),
            ("พฤกษา", "pʰrɯk.saː"),
        ]);
    }

    #[test]
    fn finals_said_twice() {
        all(&[
            ("ราชการ", "raːt.t͡ɕʰa.kaːn"),
            ("อัตรา", "ʔat.traː"),
            ("ศัตรู", "sat.truː"),
            ("อัฐิ", "ʔat.tʰi"),
        ]);
        assert!(offers("ผลไม้", 3, "pʰon.la.maːj"));
        assert!(offers("ศาสนา", 3, "saːt.sa.naː"));
    }

    #[test]
    fn prefixes_and_indic_openings() {
        all(&[
            ("ปริมาณ", "pa.ri.maːn"),
            ("เอกชน", "ʔeːk.ka.t͡ɕʰon"),
            ("บริษัท", "bɔː.ri.sat"),
            ("การอธิบาย", "kaːn.ʔa.tʰi.baːj"),
            ("มติ", "ma.ti"),
            ("มณฑล", "mon.tʰon"),
            ("บัณฑิต", "ban.dit"),
        ]);
    }

    #[test]
    fn tone_marks_change_vowel_length() {
        all(&[
            ("เล่น", "len"),
            ("แข่ง", "kʰɛŋ"),
            ("ท่อง", "tʰɔŋ"),
            ("ต้อง", "tɔŋ"),
            ("ร้อง", "rɔːŋ"),
            ("เก๊ก", "kek"),
            ("ไม้", "maːj"),
            ("ได้", "daːj"),
            ("น้ำ", "naːm"),
            ("เท้า", "tʰaːw"),
            ("ไป", "paj"),
            ("เขา", "kʰaw"),
        ]);
    }

    fn tones(word: &str) -> String {
        read_toned(word, 1)
            .first()
            .map(|(_, tones)| tones.iter().map(|t| t.name()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    }

    #[test]
    fn tones_by_class_mark_and_life() {
        let cases = [
            ("หมา", "rising"),
            ("ม้า", "high"),
            ("มา", "mid"),
            ("ไม่ได้", "falling falling"),
            ("ค่ะ", "falling"),
            ("คะ", "high"),
            ("นะ", "high"),
            ("มาก", "falling"),
            ("นก", "high"),
            ("เรียก", "falling"),
            ("กิน", "mid"),
            ("ไก่", "low"),
            ("ขาย", "rising"),
            ("ข้าว", "falling"),
            ("ปาก", "low"),
            ("โต๊ะ", "high"),
            ("เดี๋ยว", "rising"),
            ("อยู่", "low"),
            ("อยาก", "low"),
            ("หนัก", "low"),
            ("ก็", "falling"),
            ("บ่", "low"),
            // ◌ะ makes the diphthong short, so the syllable is dead: high + dead = low.
            ("ผัวะ", "low"),
            // ฑ said d is read as the mid ด.
            ("บัณฑิต", "mid low"),
            // บ่ inside a word keeps its mai ek.
            ("บ่ได้", "low falling"),
        ];
        for (word, want) in cases {
            assert_eq!(tones(word), want, "{word}");
        }
    }

    #[test]
    fn a_leading_consonant_may_set_the_tone_of_the_next_syllable() {
        let cases = [
            ("ขนม", "low rising"),
            ("สนุก", "low low"),
            ("ตลาด", "low low"),
            ("อร่อย", "low low"),
            ("เสมอ", "low rising"),
            ("แมลง", "high mid"),
            // Not before a short i or u after a mid consonant, as in Indic words.
            ("อนุญาต", "low high falling"),
            // Unless the syllable has a tone mark, which Indic words never have.
            ("องุ่น", "low low"),
            ("ตลิ่ง", "low low"),
            // A low consonant sets nothing: ชนิด is cha-nit.
            ("ชนิด", "high high"),
        ];
        for (word, want) in cases {
            assert_eq!(tones(word), want, "{word}");
        }
    }

    #[test]
    fn words_of_one_letter() {
        all(&[("ก", "kɔː"), ("ก็", "kɔː"), ("บ่", "bɔː")]);
    }

    #[test]
    fn common_mistypings_are_repaired() {
        // เ typed twice for แ, nikhahit and า for ◌ำ, a zero-width space, and a tone mark
        // typed before the vowel sign it belongs after.
        assert_eq!(say("เเม่"), "mɛː");
        assert_eq!(say("นํ้า"), "naːm");
        assert_eq!(say("คน\u{200B}"), "kʰon");
        assert_eq!(say("ท\u{0E48}\u{0E35}"), "tʰiː");
    }

    #[test]
    fn readings_are_distinct_and_ordered_by_penalty() {
        let readings = read("อนาคต", 5);
        assert!(readings.len() > 1 && readings.len() <= 5);
        assert_eq!(readings[0].penalty, 0.0);
        for pair in readings.windows(2) {
            assert!(pair[0].penalty <= pair[1].penalty);
            assert_ne!(pair[0].syls, pair[1].syls);
        }
    }

    #[test]
    fn work_is_bounded() {
        assert!(read("", 3).is_empty());
        assert!(read("cat", 3).is_empty());
        assert!(read("คน", 0).is_empty());
        assert!(read("\u{0E48}", 3).is_empty());
        assert!(read("กรรมการ", usize::MAX).len() <= MAX_READINGS);
        let longest = "กา".repeat(MAX_CHARS / 2);
        assert_eq!(read(&longest, 1)[0].syls.len(), MAX_CHARS / 2);
        assert!(read(&(longest + "ก"), 1).is_empty());
    }
}
