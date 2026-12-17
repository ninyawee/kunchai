//! What the engine remembers of the user's picks: for a Latin spelling, which Thai text the
//! user chose and how often. See docs/spec.md, "Decoder".
//!
//! The memory holds no words of its own. The decoder only uses it to prefer, among the
//! readings the buffer can already spell, the ones picked before; so it can never offer a
//! word the buffer cannot spell.
//!
//! It is kept by the host as text, one line a pick, four fields separated by tabs:
//!
//! ```text
//! spelling <TAB> thai text <TAB> times picked <TAB> when last picked
//! ```
//!
//! The spelling is lower-case letters only. "When" is not a time: it is the number of picks
//! made before this one, and only says which entries are oldest when room runs out.

use crate::convert::MAX_BUFFER;
use std::collections::BTreeMap;

/// One text picked for a spelling.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pick {
    pub text: String,
    /// How many times it was picked, halved now and then: see [`UserMemory::MAX_COUNT`].
    pub count: u32,
    /// The number of picks made before the latest pick of this one.
    pub last: u64,
}

/// See the module note.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct UserMemory {
    picks: BTreeMap<String, Vec<Pick>>,
    entries: usize,
    clock: u64,
}

impl UserMemory {
    /// The most entries kept. When one more arrives, the entry picked longest ago goes.
    pub const MAX_ENTRIES: usize = 4096;

    /// The highest count an entry reaches. A pick that would pass it first halves every count
    /// of that spelling, so an old habit fades when the user's picks change.
    pub const MAX_COUNT: u32 = 16;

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
    /// no letters, anything but ASCII letters and apostrophes, or longer than a buffer.
    pub fn spelling(latin: &str) -> Option<String> {
        let ok = |byte: u8| byte.is_ascii_alphabetic() || byte == b'\'';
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

    /// Records that the user picked `text` for `latin`. Case and apostrophes in `latin` do
    /// not matter. Nothing is recorded for a spelling `spelling` refuses, or for a text that
    /// is empty, too long, or holds a control character.
    pub fn record(&mut self, latin: &str, text: &str) {
        let Some(spelling) = UserMemory::spelling(latin) else {
            return;
        };
        if !text_is_storable(text) {
            return;
        }
        let now = self.clock;
        self.clock += 1;
        let picks = self.picks.entry(spelling).or_default();
        let known = picks.iter().position(|pick| pick.text == text);
        if known.is_some_and(|at| picks[at].count >= UserMemory::MAX_COUNT) {
            for pick in picks.iter_mut() {
                pick.count /= 2;
            }
            let before = picks.len();
            picks.retain(|pick| pick.count > 0);
            self.entries -= before - picks.len();
        }
        match picks.iter_mut().find(|pick| pick.text == text) {
            Some(pick) => {
                pick.count += 1;
                pick.last = now;
            }
            None => {
                let at = picks.partition_point(|pick| pick.text.as_str() < text);
                picks.insert(
                    at,
                    Pick {
                        text: text.to_string(),
                        count: 1,
                        last: now,
                    },
                );
                self.entries += 1;
            }
        }
        self.shrink_to(UserMemory::MAX_ENTRIES);
    }

    /// What was picked for exactly these lower-case letters, in order of text.
    pub fn picks(&self, spelling: &str) -> &[Pick] {
        self.picks.get(spelling).map_or(&[], Vec::as_slice)
    }

    /// The text the user settles on for these letters: picked at least twice, and at least
    /// twice as often as any other text for them.
    pub fn favourite(&self, spelling: &str) -> Option<&str> {
        let picks = self.picks(spelling);
        let top = picks.iter().max_by_key(|pick| pick.count)?;
        let rivals = picks.iter().filter(|pick| pick.text != top.text);
        let runner_up = rivals.map(|pick| pick.count).max().unwrap_or(0);
        (top.count >= 2 && top.count >= 2 * runner_up).then_some(top.text.as_str())
    }

    /// Every entry as text, one line each, ordered by spelling and then by Thai text. Empty
    /// when nothing is remembered.
    pub fn export(&self) -> String {
        let mut out = String::new();
        for (spelling, picks) in &self.picks {
            for pick in picks {
                out.push_str(&format!(
                    "{spelling}\t{}\t{}\t{}\n",
                    pick.text, pick.count, pick.last
                ));
            }
        }
        out
    }

    /// Replaces the memory with what `export` wrote. A line that is not four fields of the
    /// kinds `export` writes is skipped; a count above [`UserMemory::MAX_COUNT`] is lowered
    /// to it; if a spelling and text come twice, the later line wins. More than
    /// [`UserMemory::MAX_ENTRIES`] entries lose the ones picked longest ago.
    pub fn import(&mut self, text: &str) {
        *self = UserMemory::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(spelling), Some(thai), Some(count), Some(last)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let (Ok(count), Ok(last)) = (count.parse::<u32>(), last.parse::<u64>()) else {
                continue;
            };
            let lower = spelling.bytes().all(|byte| byte.is_ascii_lowercase());
            if !lower || UserMemory::spelling(spelling).is_none() || !text_is_storable(thai) {
                continue;
            }
            if count == 0 || last == u64::MAX {
                continue;
            }
            let pick = Pick {
                text: thai.to_string(),
                count: count.min(UserMemory::MAX_COUNT),
                last,
            };
            let picks = self.picks.entry(spelling.to_string()).or_default();
            match picks.binary_search_by(|known| known.text.as_str().cmp(thai)) {
                Ok(at) => picks[at] = pick,
                Err(at) => {
                    picks.insert(at, pick);
                    self.entries += 1;
                }
            }
            self.clock = self.clock.max(last + 1);
        }
        self.shrink_to(UserMemory::MAX_ENTRIES);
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

    #[test]
    fn a_pick_is_counted_under_its_letters_whatever_the_case_or_apostrophes() {
        let mut memory = UserMemory::new();
        memory.record("Pa", "ป่ะ");
        memory.record("p'a", "ป่ะ");
        memory.record("pa", "ป่า");
        let picks = memory.picks("pa");
        assert_eq!(picks.len(), 2);
        assert_eq!((picks[0].text.as_str(), picks[0].count), ("ป่ะ", 2));
        assert_eq!((picks[1].text.as_str(), picks[1].count), ("ป่า", 1));
        assert_eq!(memory.len(), 2);
        assert!(memory.picks("pah").is_empty());
    }

    #[test]
    fn what_is_not_a_spelling_or_a_text_is_not_recorded() {
        let mut memory = UserMemory::new();
        memory.record("", "คน");
        memory.record("'", "คน");
        memory.record("kon1", "คน");
        memory.record("kon", "");
        memory.record("kon", "ค\tน");
        memory.record("kon", "ค\nน");
        memory.record(&"k".repeat(MAX_BUFFER + 1), "คน");
        memory.record("kon", &"ก".repeat(UserMemory::MAX_TEXT));
        assert!(memory.is_empty());
        assert_eq!(memory.export(), "");
    }

    #[test]
    fn the_favourite_is_picked_twice_and_twice_as_often_as_the_next() {
        let mut memory = UserMemory::new();
        memory.record("pa", "ป่ะ");
        assert_eq!(memory.favourite("pa"), None);
        memory.record("pa", "ป่ะ");
        assert_eq!(memory.favourite("pa"), Some("ป่ะ"));
        memory.record("pa", "ป่า");
        assert_eq!(memory.favourite("pa"), Some("ป่ะ"));
        memory.record("pa", "ป่า");
        assert_eq!(memory.favourite("pa"), None);
        memory.record("pa", "ป่า");
        memory.record("pa", "ป่า");
        assert_eq!(memory.favourite("pa"), Some("ป่า"));
        assert_eq!(memory.favourite("pai"), None);
    }

    #[test]
    fn counts_halve_at_the_top_so_a_new_habit_can_overtake() {
        let mut memory = UserMemory::new();
        for _ in 0..40 {
            memory.record("mai", "ไม่");
        }
        memory.record("mai", "ไหม");
        let count = |memory: &UserMemory, text: &str| {
            let picks = memory.picks("mai");
            picks
                .iter()
                .find(|pick| pick.text == text)
                .map(|pick| pick.count)
        };
        assert!(count(&memory, "ไม่").expect("still remembered") <= UserMemory::MAX_COUNT);
        for _ in 0..UserMemory::MAX_COUNT {
            memory.record("mai", "ไหม");
        }
        for _ in 0..UserMemory::MAX_COUNT {
            memory.record("mai", "ไหม");
        }
        assert!(count(&memory, "ไหม") > count(&memory, "ไม่"));
        assert_eq!(memory.len(), memory.picks("mai").len());
    }

    #[test]
    fn export_is_ordered_and_import_gives_the_same_memory_back() {
        let mut memory = UserMemory::new();
        memory.record("pa", "ป่ะ");
        memory.record("kon", "คน");
        memory.record("pa", "ป่า");
        memory.record("pa", "ป่ะ");
        let text = memory.export();
        assert_eq!(text, "kon\tคน\t1\t1\npa\tป่ะ\t2\t3\npa\tป่า\t1\t2\n");
        let mut restored = UserMemory::new();
        restored.record("old", "เก่า");
        restored.import(&text);
        assert_eq!(restored, memory);
        assert_eq!(restored.export(), text);
        // The clock carries on, so the next pick is the newest.
        restored.record("kon", "ก้น");
        assert_eq!(restored.picks("kon")[0].last, 4);
    }

    #[test]
    fn import_skips_lines_it_cannot_read() {
        let mut memory = UserMemory::new();
        memory.import(concat!(
            "# a comment\n",
            "\n",
            "kon\tคน\n",
            "kon\tคน\tmany\t1\n",
            "kon\tคน\t2\tlater\n",
            "kon\tคน\t0\t1\n",
            "Kon\tคน\t2\t1\n",
            "k'on\tคน\t2\t1\n",
            "kon\t\t2\t1\n",
            "kon\tคน\t-2\t1\n",
            "pa\tป่ะ\t3\t7\textra\n",
            "pa\tป่า\t999\t2\r\n",
        ));
        assert_eq!(memory.export(), "pa\tป่ะ\t3\t7\npa\tป่า\t16\t2\n");
        memory.import("not a memory at all");
        assert!(memory.is_empty());
    }

    #[test]
    fn a_later_line_for_the_same_pick_replaces_the_earlier() {
        let mut memory = UserMemory::new();
        memory.import("pa\tป่ะ\t3\t7\npa\tป่ะ\t5\t9\n");
        assert_eq!(memory.export(), "pa\tป่ะ\t5\t9\n");
        assert_eq!(memory.len(), 1);
    }

    #[test]
    fn the_oldest_entries_go_when_the_memory_is_full() {
        let mut memory = UserMemory::new();
        let spelling = |n: usize| {
            let letter = |n: usize| (b'a' + (n % 26) as u8) as char;
            format!("{}{}{}", letter(n / 676), letter(n / 26), letter(n))
        };
        for n in 0..UserMemory::MAX_ENTRIES + 10 {
            memory.record(&spelling(n), "คน");
        }
        assert_eq!(memory.len(), UserMemory::MAX_ENTRIES);
        assert_eq!(memory.export().lines().count(), UserMemory::MAX_ENTRIES);
        assert!(memory.picks(&spelling(9)).is_empty());
        assert_eq!(memory.picks(&spelling(10)).len(), 1);

        // An import larger than the limit keeps the newest lines, wherever they stand.
        let mut lines = String::new();
        for n in 0..UserMemory::MAX_ENTRIES + 10 {
            let age = (UserMemory::MAX_ENTRIES + 10 - n) as u64;
            lines.push_str(&format!("{}\tคน\t1\t{age}\n", spelling(n)));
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
}
