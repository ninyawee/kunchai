//! What the engine remembers of the user's picks: for a Latin spelling, which Thai word the
//! user chose over the engine's own first choice, after which word, and how far it had to be
//! moved up. See docs/spec.md, "Decoder".
//!
//! The memory holds no words of its own. The decoder only uses it to make cheaper, among the
//! readings the buffer can already spell, the words picked before; so it can never offer a
//! word the buffer cannot spell. It holds words, never whole phrases: a phrase the user
//! picks is remembered as the words of it that the engine got wrong, each after the word
//! before it.
//!
//! It is kept by the host as text, one line an entry, six fields separated by tabs:
//!
//! ```text
//! spelling <TAB> word before <TAB> thai word <TAB> times picked <TAB> lift <TAB> when last picked
//! ```
//!
//! The spelling is lower-case letters only: the apostrophes and tone digits typed with them
//! are not kept. The word before is the word before it in what
//! the user picked or, for the first word of a pick, the word the buffer followed; it is
//! empty when no word was known, and the entry then holds whatever comes before. The lift
//! is how much cheaper the word is made, in hundredths of a nat. "When" is not a time: it
//! is the number of picks made before this one, and only says which entries are oldest
//! when room runs out. Lines of any other shape, such as the four-field lines of earlier versions,
//! are skipped.

use crate::convert::MAX_BUFFER;
use crate::num;
use crate::prelude::*;
use alloc::collections::BTreeMap;

/// One word picked for a spelling.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pick {
    /// The word before it: in what the user picked, or for its first word the word the
    /// buffer followed. Empty when none was known: the entry then holds after any word.
    pub before: String,
    pub text: String,
    /// How many times it was picked, up to [`UserMemory::MAX_COUNT`].
    pub count: u32,
    /// How much cheaper the word is made, in hundredths of a nat, up to
    /// [`UserMemory::MAX_LIFT`].
    pub lift: u32,
    /// The number of picks made before the latest pick of this one.
    pub last: u64,
}

impl Pick {
    /// The lift in nats.
    pub fn lift(&self) -> f32 {
        self.lift as f32 / 100.0
    }
}

/// See the module note.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct UserMemory {
    /// For each spelling, its entries in order of word before and then text.
    picks: BTreeMap<String, Vec<Pick>>,
    entries: usize,
    clock: u64,
}

impl UserMemory {
    /// The most entries kept. When one more arrives, the entry picked longest ago goes.
    pub const MAX_ENTRIES: usize = 4096;

    /// The highest count kept. Only whether a word was picked once or more matters.
    pub const MAX_COUNT: u32 = 16;

    /// The most an entry can lift its word, in hundredths of a nat: 16 nats, enough for a
    /// rare name in a phrase to pass the common word it sounds like. A buffer's ranking
    /// moves by at most this much for each remembered word it can be read with, and not at
    /// all if it has none.
    pub const MAX_LIFT: u32 = 1600;

    /// The longest Thai text remembered, in bytes.
    pub const MAX_TEXT: usize = 256;

    pub fn new() -> UserMemory {
        UserMemory::default()
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// The letters of `latin` in lower case, or `None` if that is not a spelling to remember:
    /// no letters, anything but ASCII letters, apostrophes and the tone digits `0` to `4`, or
    /// longer than a buffer. Tone digits are left out like apostrophes: a word is remembered
    /// for its letters, whatever tone was typed with them.
    pub fn spelling(latin: &str) -> Option<String> {
        let ok = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'\'' | b'0'..=b'4');
        if latin.len() > MAX_BUFFER || !latin.bytes().all(ok) {
            return None;
        }
        let letters: String = latin
            .chars()
            .filter(char::is_ascii_alphabetic)
            .map(|letter| letter.to_ascii_lowercase())
            .collect();
        (!letters.is_empty()).then_some(letters)
    }

    /// Records that the user picked `text` for `latin` after the word `before` (empty for
    /// any word), and makes its lift larger by `top_up` nats: all of it from the second pick
    /// on, `once` of it (0 to 1) on the first. Case and apostrophes in `latin` do not
    /// matter. Nothing is recorded for a spelling `spelling` refuses, or for a text or word
    /// before that is too long or holds a control character, or an empty text.
    pub fn record(&mut self, latin: &str, before: &str, text: &str, top_up: f32, once: f32) {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return;
        };
        if !text_is_storable(text) || !(before.is_empty() || text_is_storable(before)) {
            return;
        }
        let now = self.clock;
        self.clock = self.clock.saturating_add(1);
        let picks = self.picks.entry(spelling).or_default();
        let key = |pick: &Pick| (pick.before.as_str(), pick.text.as_str()).cmp(&(before, text));
        let at = match picks.binary_search_by(key) {
            Ok(at) => at,
            Err(at) => {
                picks.insert(
                    at,
                    Pick {
                        before: before.to_string(),
                        text: text.to_string(),
                        count: 0,
                        lift: 0,
                        last: now,
                    },
                );
                self.entries += 1;
                at
            }
        };
        let pick = &mut picks[at];
        pick.count = (pick.count + 1).min(UserMemory::MAX_COUNT);
        let part = if pick.count >= 2 {
            1.0
        } else {
            once.clamp(0.0, 1.0)
        };
        let added = num::round(top_up.max(0.0) * part * 100.0);
        // `as` saturates, and a NaN top-up adds nothing.
        let added = if added.is_nan() { 0 } else { added as u32 };
        pick.lift = pick.lift.saturating_add(added).min(UserMemory::MAX_LIFT);
        pick.last = now;
        self.shrink_to(UserMemory::MAX_ENTRIES);
    }

    /// Makes the lift of an entry already recorded larger by `nats`, up to
    /// [`UserMemory::MAX_LIFT`], without counting a pick. Returns whether it grew.
    pub fn raise(&mut self, latin: &str, before: &str, text: &str, nats: f32) -> bool {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return false;
        };
        let Some(pick) = self.picks.get_mut(&spelling).and_then(|picks| {
            picks
                .iter_mut()
                .find(|pick| pick.before == before && pick.text == text)
        }) else {
            return false;
        };
        let added = num::ceil(nats.max(0.0) * 100.0);
        let added = if added.is_nan() { 0 } else { added as u32 };
        let lift = pick.lift.saturating_add(added).min(UserMemory::MAX_LIFT);
        let grew = lift > pick.lift;
        pick.lift = lift;
        grew
    }

    /// Sets the lift of an entry already recorded to `nats`, rounded to a hundredth, between
    /// 0 and [`UserMemory::MAX_LIFT`]. Returns whether there was such an entry.
    pub fn set_lift(&mut self, latin: &str, before: &str, text: &str, nats: f32) -> bool {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return false;
        };
        let Some(pick) = self.picks.get_mut(&spelling).and_then(|picks| {
            picks
                .iter_mut()
                .find(|pick| pick.before == before && pick.text == text)
        }) else {
            return false;
        };
        let lift = num::round(nats.max(0.0) * 100.0);
        let lift = if lift.is_nan() { 0 } else { lift as u32 };
        pick.lift = lift.min(UserMemory::MAX_LIFT);
        true
    }

    /// How many times `text` was picked for `latin` after `before`: 0 when never.
    pub fn count(&self, latin: &str, before: &str, text: &str) -> u32 {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return 0;
        };
        self.picks(&spelling)
            .iter()
            .find(|pick| pick.before == before && pick.text == text)
            .map_or(0, |pick| pick.count)
    }

    /// Forgets that `text` was picked for `latin` after `before`, and returns the lift it
    /// had, in nats: 0 when there was no such entry.
    pub fn forget(&mut self, latin: &str, before: &str, text: &str) -> f32 {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return 0.0;
        };
        let Some(picks) = self.picks.get_mut(&spelling) else {
            return 0.0;
        };
        let key = |pick: &Pick| (pick.before.as_str(), pick.text.as_str()).cmp(&(before, text));
        let Ok(at) = picks.binary_search_by(key) else {
            return 0.0;
        };
        let gone = picks.remove(at);
        self.entries -= 1;
        if picks.is_empty() {
            self.picks.remove(&spelling);
        }
        gone.lift()
    }

    /// The lift of `text` for `latin` after `before`, in nats: 0 when it is not remembered.
    pub fn lift(&self, latin: &str, before: &str, text: &str) -> f32 {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return 0.0;
        };
        self.picks(&spelling)
            .iter()
            .find(|pick| pick.before == before && pick.text == text)
            .map_or(0.0, Pick::lift)
    }

    /// What was picked for exactly these lower-case letters, in order of word before and
    /// then of text.
    pub fn picks(&self, spelling: &str) -> &[Pick] {
        self.picks.get(spelling).map_or(&[], Vec::as_slice)
    }

    /// The word the user settled on for exactly these letters, whatever comes before: of the
    /// entries for any word before that were picked at least twice and whose text
    /// `spellable` accepts, the one picked last.
    pub fn favourite(
        &self,
        spelling: &str,
        mut spellable: impl FnMut(&str) -> bool,
    ) -> Option<&str> {
        self.picks(spelling)
            .iter()
            .filter(|pick| pick.before.is_empty() && pick.count >= 2)
            .filter(|pick| spellable(&pick.text))
            .max_by_key(|pick| pick.last)
            .map(|pick| pick.text.as_str())
    }

    /// Keeps only the entries `keep` accepts, given their word before and text.
    pub fn retain(&mut self, mut keep: impl FnMut(&str, &str) -> bool) {
        for picks in self.picks.values_mut() {
            picks.retain(|pick| keep(&pick.before, &pick.text));
        }
        self.picks.retain(|_, picks| !picks.is_empty());
        self.entries = self.picks.values().map(Vec::len).sum();
    }

    /// Every entry as text, one line each, ordered by spelling, word before and Thai text.
    /// Empty when nothing is remembered.
    pub fn export(&self) -> String {
        let mut out = String::new();
        for (spelling, picks) in &self.picks {
            for pick in picks {
                out.push_str(&format!(
                    "{spelling}\t{}\t{}\t{}\t{}\t{}\n",
                    pick.before, pick.text, pick.count, pick.lift, pick.last
                ));
            }
        }
        out
    }

    /// Replaces the memory with what `export` wrote. A line that is not six fields of the
    /// kinds `export` writes is skipped; a count or lift above its limit is lowered to it; if
    /// an entry comes twice, the later line wins. More than [`UserMemory::MAX_ENTRIES`]
    /// entries lose the ones picked longest ago. If the numbers of the picks run high, they
    /// are numbered again from 0 in the order the picks were made, so the clock never runs
    /// out.
    pub fn import(&mut self, text: &str) {
        *self = UserMemory::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let [spelling, before, thai, count, lift, last] = fields[..] else {
                continue;
            };
            let (Ok(count), Ok(lift), Ok(last)) = (
                count.parse::<u32>(),
                lift.parse::<u32>(),
                last.parse::<u64>(),
            ) else {
                continue;
            };
            let lower = spelling.bytes().all(|byte| byte.is_ascii_lowercase());
            let before_ok = before.is_empty() || text_is_storable(before);
            if !lower || UserMemory::spelling(spelling).is_none() || !text_is_storable(thai) {
                continue;
            }
            if !before_ok || count == 0 {
                continue;
            }
            let pick = Pick {
                before: before.to_string(),
                text: thai.to_string(),
                count: count.min(UserMemory::MAX_COUNT),
                lift: lift.min(UserMemory::MAX_LIFT),
                last,
            };
            let picks = self.picks.entry(spelling.to_string()).or_default();
            let key =
                |known: &Pick| (known.before.as_str(), known.text.as_str()).cmp(&(before, thai));
            match picks.binary_search_by(key) {
                Ok(at) => picks[at] = pick,
                Err(at) => {
                    picks.insert(at, pick);
                    self.entries += 1;
                }
            }
        }
        self.shrink_to(UserMemory::MAX_ENTRIES);
        let latest = self.picks.values().flatten().map(|pick| pick.last).max();
        self.clock = latest.map_or(0, |last| last.saturating_add(1));
        if self.clock > u64::MAX / 2 {
            self.renumber();
        }
    }

    /// Numbers the picks 0, 1, 2 … in the order they were made, ties in the order of
    /// spelling, and sets the clock after the last.
    fn renumber(&mut self) {
        let mut order: Vec<(u64, usize, usize)> = Vec::with_capacity(self.entries);
        for (index, picks) in self.picks.values().enumerate() {
            order.extend(
                picks
                    .iter()
                    .enumerate()
                    .map(|(at, pick)| (pick.last, index, at)),
            );
        }
        order.sort_unstable();
        let mut numbers = vec![Vec::new(); self.picks.len()];
        for (index, picks) in self.picks.values().enumerate() {
            numbers[index] = vec![0u64; picks.len()];
        }
        for (number, &(_, index, at)) in order.iter().enumerate() {
            numbers[index][at] = number as u64;
        }
        for (picks, numbers) in self.picks.values_mut().zip(numbers) {
            for (pick, number) in picks.iter_mut().zip(numbers) {
                pick.last = number;
            }
        }
        self.clock = order.len() as u64;
    }

    /// Drops the entries picked longest ago until at most `limit` are left.
    fn shrink_to(&mut self, limit: usize) {
        if self.entries <= limit {
            return;
        }
        let mut ages: Vec<u64> = self
            .picks
            .values()
            .flatten()
            .map(|pick| pick.last)
            .collect();
        ages.sort_unstable();
        let mut excess = self.entries - limit;
        let oldest_kept = ages[excess];
        for picks in self.picks.values_mut() {
            picks.retain(|pick| {
                let drop = pick.last < oldest_kept && excess > 0;
                if drop {
                    excess -= 1;
                }
                !drop
            });
        }
        // Entries that share the cut-off age: drop in order of spelling until the count fits.
        for picks in self.picks.values_mut() {
            picks.retain(|pick| {
                let drop = pick.last == oldest_kept && excess > 0;
                if drop {
                    excess -= 1;
                }
                !drop
            });
        }
        self.picks.retain(|_, picks| !picks.is_empty());
        self.entries = limit;
    }
}

fn text_is_storable(text: &str) -> bool {
    !text.is_empty() && text.len() <= UserMemory::MAX_TEXT && !text.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'m>(memory: &'m UserMemory, spelling: &str, text: &str) -> Option<&'m Pick> {
        memory
            .picks(spelling)
            .iter()
            .find(|pick| pick.text == text && pick.before.is_empty())
    }

    #[test]
    fn a_pick_is_counted_under_its_letters_whatever_the_case_or_apostrophes() {
        let mut memory = UserMemory::new();
        memory.record("Pa", "", "ป่ะ", 1.0, 0.5);
        memory.record("p'a", "", "ป่ะ", 1.0, 0.5);
        memory.record("pa1", "", "ป่า", 1.0, 0.5);
        memory.record("pa", "ไป", "ป่า", 1.0, 0.5);
        let picks = memory.picks("pa");
        assert_eq!(picks.len(), 3);
        assert_eq!(
            entry(&memory, "pa", "ป่ะ").map(|p| (p.count, p.lift)),
            Some((2, 150))
        );
        assert_eq!(
            entry(&memory, "pa", "ป่า").map(|p| (p.count, p.lift)),
            Some((1, 50))
        );
        assert_eq!(memory.lift("pa", "ไป", "ป่า"), 0.5);
        assert_eq!(memory.len(), 3);
        assert!(memory.picks("pah").is_empty());
    }

    #[test]
    fn what_is_not_a_spelling_or_a_text_is_not_recorded() {
        let mut memory = UserMemory::new();
        memory.record("", "", "คน", 1.0, 1.0);
        memory.record("'", "", "คน", 1.0, 1.0);
        memory.record("kon5", "", "คน", 1.0, 1.0);
        memory.record("kon", "", "", 1.0, 1.0);
        memory.record("kon", "", "ค\tน", 1.0, 1.0);
        memory.record("kon", "ค\tน", "คน", 1.0, 1.0);
        memory.record("kon", "", "ค\nน", 1.0, 1.0);
        memory.record(&"k".repeat(MAX_BUFFER + 1), "", "คน", 1.0, 1.0);
        memory.record("kon", "", &"ก".repeat(UserMemory::MAX_TEXT), 1.0, 1.0);
        assert!(memory.is_empty());
        assert_eq!(memory.export(), "");
    }

    #[test]
    fn the_lift_grows_by_what_each_pick_asks_and_stops_at_its_limit() {
        let mut memory = UserMemory::new();
        memory.record("kao", "", "ข้าว", 3.0, 0.5);
        assert_eq!(memory.lift("kao", "", "ข้าว"), 1.5);
        memory.record("kao", "", "ข้าว", 1.0, 0.5);
        assert_eq!(memory.lift("kao", "", "ข้าว"), 2.5);
        memory.record("kao", "", "ข้าว", -4.0, 0.5);
        memory.record("kao", "", "ข้าว", f32::NAN, 0.5);
        assert_eq!(memory.lift("kao", "", "ข้าว"), 2.5);
        for _ in 0..100 {
            memory.record("kao", "", "ข้าว", f32::INFINITY, 0.5);
        }
        assert_eq!(
            entry(&memory, "kao", "ข้าว").map(|p| p.lift),
            Some(UserMemory::MAX_LIFT)
        );
        assert_eq!(
            entry(&memory, "kao", "ข้าว").map(|p| p.count),
            Some(UserMemory::MAX_COUNT)
        );
        assert_eq!(memory.forget("kao", "", "ข้าว"), 16.0);
        assert_eq!(memory.forget("kao", "", "ข้าว"), 0.0);
        assert!(memory.is_empty());
    }

    #[test]
    fn the_favourite_is_the_word_picked_last_of_those_picked_twice_that_the_letters_spell() {
        let mut memory = UserMemory::new();
        let any = |_: &str| true;
        memory.record("pa", "", "ป่ะ", 1.0, 0.5);
        assert_eq!(memory.favourite("pa", any), None);
        memory.record("pa", "", "ป่ะ", 1.0, 0.5);
        assert_eq!(memory.favourite("pa", any), Some("ป่ะ"));
        // Only for any word before.
        memory.record("pa", "ไป", "ป่า", 1.0, 0.5);
        memory.record("pa", "ไป", "ป่า", 1.0, 0.5);
        assert_eq!(memory.favourite("pa", any), Some("ป่ะ"));
        memory.record("pa", "", "ป่า", 1.0, 0.5);
        memory.record("pa", "", "ป่า", 1.0, 0.5);
        assert_eq!(memory.favourite("pa", any), Some("ป่า"));
        // A text the letters cannot spell (a stale entry) is passed over.
        assert_eq!(memory.favourite("pa", |text| text != "ป่า"), Some("ป่ะ"));
        assert_eq!(memory.favourite("pai", any), None);
    }

    #[test]
    fn export_is_ordered_and_import_gives_the_same_memory_back() {
        let mut memory = UserMemory::new();
        memory.record("pa", "", "ป่ะ", 1.0, 0.5);
        memory.record("kon", "", "คน", 1.0, 0.5);
        memory.record("pa", "ไป", "ป่า", 2.0, 0.5);
        memory.record("pa", "", "ป่ะ", 1.0, 0.5);
        let text = memory.export();
        assert_eq!(
            text,
            "kon\t\tคน\t1\t50\t1\npa\t\tป่ะ\t2\t150\t3\npa\tไป\tป่า\t1\t100\t2\n"
        );
        let mut restored = UserMemory::new();
        restored.record("old", "", "เก่า", 1.0, 0.5);
        restored.import(&text);
        assert_eq!(restored.export(), text);
        // The clock carries on, so the next pick is the newest.
        restored.record("kon", "", "ก้น", 1.0, 0.5);
        assert_eq!(entry(&restored, "kon", "ก้น").map(|p| p.last), Some(4));
    }

    #[test]
    fn import_skips_lines_it_cannot_read_and_the_old_four_field_lines() {
        let mut memory = UserMemory::new();
        memory.import(concat!(
            "# a comment\n",
            "\n",
            "kon\tคน\t2\t1\n",
            "kon\t\tคน\tmany\t1\t1\n",
            "kon\t\tคน\t2\tfar\t1\n",
            "kon\t\tคน\t2\t1\tlater\n",
            "kon\t\tคน\t0\t1\t1\n",
            "Kon\t\tคน\t2\t1\t1\n",
            "k'on\t\tคน\t2\t1\t1\n",
            "kon\t\t\t2\t1\t1\n",
            "kon\t\tคน\t-2\t1\t1\n",
            "pa\t\tป่ะ\t3\t40\t7\textra\n",
            "pa\t\tป่ะ\t3\t40\t7\n",
            "pa\tไป\tป่า\t999\t99999\t2\r\n",
        ));
        assert_eq!(
            memory.export(),
            "pa\t\tป่ะ\t3\t40\t7\npa\tไป\tป่า\t16\t1600\t2\n"
        );
        memory.import("not a memory at all");
        assert!(memory.is_empty());
    }

    #[test]
    fn a_later_line_for_the_same_entry_replaces_the_earlier() {
        let mut memory = UserMemory::new();
        memory.import("pa\t\tป่ะ\t3\t10\t7\npa\t\tป่ะ\t5\t20\t9\n");
        assert_eq!(memory.export(), "pa\t\tป่ะ\t5\t20\t9\n");
        assert_eq!(memory.len(), 1);
    }

    #[test]
    fn a_clock_near_its_end_is_numbered_again_and_never_overflows() {
        let mut memory = UserMemory::new();
        memory.import(&format!(
            "kon\t\tคน\t2\t100\t{}\npa\t\tป่า\t1\t50\t{}\n",
            u64::MAX - 1,
            u64::MAX
        ));
        assert_eq!(memory.len(), 2);
        memory.record("mai", "", "ไม่", 1.0, 0.5);
        memory.record("mai", "", "ไม่", 1.0, 0.5);
        let mut again = UserMemory::new();
        again.import(&memory.export());
        assert_eq!(again.len(), 3);
        // The newest pick is still the newest.
        assert_eq!(entry(&again, "mai", "ไม่").map(|p| p.last), Some(3));
        assert_eq!(entry(&again, "pa", "ป่า").map(|p| p.last), Some(1));

        let mut full = UserMemory {
            clock: u64::MAX,
            ..UserMemory::default()
        };
        full.record("kon", "", "คน", 1.0, 0.5);
        full.record("kon", "", "คน", 1.0, 0.5);
        assert_eq!(entry(&full, "kon", "คน").map(|p| p.count), Some(2));
    }

    #[test]
    fn the_oldest_entries_go_when_the_memory_is_full() {
        let mut memory = UserMemory::new();
        let spelling = |n: usize| {
            let letter = |n: usize| (b'a' + (n % 26) as u8) as char;
            format!("{}{}{}", letter(n / 676), letter(n / 26), letter(n))
        };
        for n in 0..UserMemory::MAX_ENTRIES + 10 {
            memory.record(&spelling(n), "", "คน", 1.0, 0.5);
        }
        assert_eq!(memory.len(), UserMemory::MAX_ENTRIES);
        assert_eq!(memory.export().lines().count(), UserMemory::MAX_ENTRIES);
        assert!(memory.picks(&spelling(9)).is_empty());
        assert_eq!(memory.picks(&spelling(10)).len(), 1);

        // An import larger than the limit keeps the newest lines, wherever they stand.
        let mut lines = String::new();
        for n in 0..UserMemory::MAX_ENTRIES + 10 {
            let age = (UserMemory::MAX_ENTRIES + 10 - n) as u64;
            lines.push_str(&format!("{}\t\tคน\t1\t50\t{age}\n", spelling(n)));
        }
        memory.import(&lines);
        assert_eq!(memory.len(), UserMemory::MAX_ENTRIES);
        assert_eq!(memory.picks(&spelling(0)).len(), 1);
        assert!(
            memory
                .picks(&spelling(UserMemory::MAX_ENTRIES + 9))
                .is_empty()
        );
    }

    #[test]
    fn retain_keeps_the_count_of_entries_right() {
        let mut memory = UserMemory::new();
        memory.record("pa", "", "ป่ะ", 1.0, 0.5);
        memory.record("pa", "", "ป่ะป่า", 1.0, 0.5);
        memory.record("kon", "", "คน", 1.0, 0.5);
        memory.retain(|_, text| text != "ป่ะป่า");
        assert_eq!(memory.len(), 2);
        assert_eq!(memory.export().lines().count(), 2);
    }
}
