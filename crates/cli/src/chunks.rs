//! One typed line, converted piece by piece.
//!
//! A line is split on spaces. Each piece is one buffer for the engine, converted with the
//! piece before it as left context, and the results are joined with the same spaces. This is
//! what `decode`, `repl` and `eval` all do with their input.

use kunchai_core::convert::{Conversion, Convert, LeftContext};
use kunchai_core::latin::Buffer;

/// One space-separated piece of a line, and what the engine offered for it.
#[derive(Clone, PartialEq, Debug)]
pub struct Chunk {
    /// The piece as typed.
    pub latin: String,
    /// The context the piece was converted with. `None` when it was not given to the engine:
    /// it is empty, too long, or holds something other than letters, apostrophes and tone
    /// digits.
    pub left: Option<LeftContext>,
    /// What the engine offered. Empty when the piece was not given to the engine.
    pub conversion: Conversion,
}

impl Chunk {
    /// What this piece becomes: its first full reading, or the Latin as typed when it has none.
    pub fn text(&self) -> &str {
        match self.conversion.full.first() {
            Some(best) => &best.text,
            None => &self.latin,
        }
    }

    /// The context this piece gives the next one: the last word of its first full reading.
    /// With no full reading, the next piece cannot know what is to its left.
    fn context_for_next(&self) -> LeftContext {
        let last_word = self
            .conversion
            .full
            .first()
            .and_then(|best| best.words.last())
            .map(|word| word.text.clone());
        LeftContext {
            last_word,
            at_start: false,
        }
    }
}

/// True when `piece` is something an engine accepts (`Buffer::parse`): ASCII letters,
/// apostrophes and tone digits `0` to `4`, each digit right after a letter; at least one
/// and at most `MAX_BUFFER` bytes.
pub fn is_buffer(piece: &str) -> bool {
    !piece.is_empty() && Buffer::parse(piece).is_some()
}

/// Converts `line` piece by piece, with the left context a session gives when the line is
/// typed into it: the first piece with none (a session never knows it is at the start of a
/// sentence), each later one with the last word of the piece before it, as after Space. A
/// piece the engine cannot take is kept as typed and leaves the next piece with no known
/// left context. An empty piece (two spaces in a row) is kept and changes nothing.
pub fn convert_line(engine: &dyn Convert, line: &str) -> Vec<Chunk> {
    let mut left = LeftContext::default();
    let mut chunks = Vec::new();
    for piece in line.split(' ') {
        if piece.is_empty() {
            chunks.push(Chunk {
                latin: String::new(),
                left: None,
                conversion: Conversion::default(),
            });
            continue;
        }
        let chunk = if is_buffer(piece) {
            Chunk {
                latin: piece.to_string(),
                conversion: engine.convert(piece, &left),
                left: Some(left),
            }
        } else {
            Chunk {
                latin: piece.to_string(),
                left: None,
                conversion: Conversion::default(),
            }
        };
        left = chunk.context_for_next();
        chunks.push(chunk);
    }
    chunks
}

/// The converted line: every piece's text, joined with the spaces that separated them.
pub fn joined(chunks: &[Chunk]) -> String {
    chunks
        .iter()
        .map(Chunk::text)
        .collect::<Vec<&str>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kunchai_core::convert::{Candidate, CandidateWord, MAX_BUFFER};
    use kunchai_core::session::{Key, Session};
    use kunchai_core::toy::ToyEngine;
    use std::cell::RefCell;

    /// Records every buffer and context it is given, and reads a buffer as the words listed
    /// for it, one full reading. A buffer that is not listed has no reading.
    struct Recorder {
        readings: Vec<(&'static str, Vec<&'static str>)>,
        seen: RefCell<Vec<(String, LeftContext)>>,
    }

    impl Recorder {
        fn new(readings: &[(&'static str, &[&'static str])]) -> Recorder {
            Recorder {
                readings: readings
                    .iter()
                    .map(|(latin, words)| (*latin, words.to_vec()))
                    .collect(),
                seen: RefCell::new(Vec::new()),
            }
        }

        fn seen(&self) -> Vec<(String, LeftContext)> {
            self.seen.borrow().clone()
        }
    }

    impl Convert for Recorder {
        fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
            self.seen
                .borrow_mut()
                .push((latin.to_string(), left.clone()));
            let mut conversion = Conversion::default();
            if let Some((_, words)) = self.readings.iter().find(|(known, _)| *known == latin) {
                conversion.full.push(Candidate {
                    text: words.concat(),
                    latin_len: latin.len(),
                    words: words
                        .iter()
                        .map(|word| CandidateWord {
                            text: word.to_string(),
                            latin: 0..latin.len(),
                        })
                        .collect(),
                    cost: 0.0,
                });
            }
            conversion
        }

        fn learn(
            &mut self,
            _latin: &str,
            _left: &LeftContext,
            _picked: &Candidate,
            _over: Option<&Candidate>,
        ) {
        }
    }

    /// What a session converts its first buffer with.
    fn start() -> LeftContext {
        LeftContext::default()
    }

    fn after(word: &str) -> LeftContext {
        LeftContext {
            last_word: Some(word.to_string()),
            at_start: false,
        }
    }

    fn unknown() -> LeftContext {
        LeftContext {
            last_word: None,
            at_start: false,
        }
    }

    #[test]
    fn spaces_in_the_line_map_to_spaces_in_the_result() {
        let engine = ToyEngine::new();
        assert_eq!(joined(&convert_line(&engine, "kon narak")), "คน น่ารัก");
        assert_eq!(
            joined(&convert_line(&engine, "kraikinkai  kunmaechop ")),
            "ใครกินไก่  คุณแม่ชอบ "
        );
    }

    #[test]
    fn a_piece_with_no_full_reading_stays_as_typed() {
        let engine = ToyEngine::new();
        let chunks = convert_line(&engine, "kon konzzz dee");
        assert_eq!(joined(&chunks), "คน konzzz ดี");
        assert!(chunks[1].conversion.full.is_empty());
        assert_eq!(chunks[1].conversion.prefix[0].text, "คน");
    }

    #[test]
    fn an_empty_line_is_one_empty_piece() {
        let engine = ToyEngine::new();
        let chunks = convert_line(&engine, "");
        assert_eq!(chunks.len(), 1);
        assert_eq!(joined(&chunks), "");
    }

    #[test]
    fn each_piece_gets_the_last_word_of_the_piece_before() {
        let engine = Recorder::new(&[
            ("kunmaechop", &["คุณแม่", "ชอบ"]),
            ("kin", &["กิน"]),
            ("kai", &["ไข่"]),
        ]);
        let chunks = convert_line(&engine, "kunmaechop kin kai");
        assert_eq!(joined(&chunks), "คุณแม่ชอบ กิน ไข่");
        assert_eq!(
            engine.seen(),
            [
                ("kunmaechop".to_string(), start()),
                ("kin".to_string(), after("ชอบ")),
                ("kai".to_string(), after("กิน")),
            ]
        );
        assert_eq!(chunks[1].left, Some(after("ชอบ")));
    }

    #[test]
    fn a_piece_with_no_reading_leaves_the_next_without_context() {
        let engine = Recorder::new(&[("kin", &["กิน"]), ("kai", &["ไข่"])]);
        convert_line(&engine, "kin what kai");
        assert_eq!(
            engine.seen(),
            [
                ("kin".to_string(), start()),
                ("what".to_string(), after("กิน")),
                ("kai".to_string(), unknown()),
            ]
        );
    }

    #[test]
    fn an_empty_piece_keeps_the_context() {
        let engine = Recorder::new(&[("kin", &["กิน"]), ("kai", &["ไข่"])]);
        let chunks = convert_line(&engine, " kin  kai");
        assert_eq!(joined(&chunks), " กิน  ไข่");
        assert_eq!(
            engine.seen(),
            [
                ("kin".to_string(), start()),
                ("kai".to_string(), after("กิน")),
            ]
        );
    }

    /// Types `line` into a session, committing each piece's first row with Space and typing
    /// the space after it, and returns the context each whole piece was converted with.
    fn contexts_a_session_gives(engine: &mut Recorder, line: &str) -> Vec<(String, LeftContext)> {
        let mut session = Session::new();
        for piece in line.split(' ') {
            for letter in piece.chars() {
                session.handle_key(Key::Char(letter), engine);
            }
            session.handle_key(Key::Space, engine);
            session.handle_key(Key::Space, engine);
        }
        let pieces: Vec<&str> = line.split(' ').collect();
        let mut seen = engine.seen();
        seen.retain(|(latin, _)| pieces.contains(&latin.as_str()));
        seen
    }

    #[test]
    fn each_piece_gets_the_context_a_session_would_give_it() {
        let readings: &[(&str, &[&str])] = &[
            ("kunmaechop", &["คุณแม่", "ชอบ"]),
            ("kin", &["กิน"]),
            ("kai", &["ไข่"]),
        ];
        let line = "kunmaechop kin kai";
        let mut typed = Recorder::new(readings);
        let in_a_session = contexts_a_session_gives(&mut typed, line);
        let converted = Recorder::new(readings);
        convert_line(&converted, line);
        assert_eq!(converted.seen(), in_a_session);
    }

    #[test]
    fn what_an_engine_does_not_accept_is_never_sent_to_it() {
        let too_long = "k".repeat(MAX_BUFFER + 1);
        let longest = "k".repeat(MAX_BUFFER);
        let engine = Recorder::new(&[("kin", &["กิน"])]);
        let line = format!("kin5 กิน kin! {too_long} {longest} mai'ao KIN 2kin kin22 kin2");
        let chunks = convert_line(&engine, &line);
        let sent: Vec<String> = engine.seen().into_iter().map(|(latin, _)| latin).collect();
        // A digit is taken only as a tone: 0 to 4, right after a letter.
        assert_eq!(sent, [longest.as_str(), "mai'ao", "KIN", "kin2"]);
        assert_eq!(joined(&chunks), line);
        assert_eq!(chunks[0].left, None);
        assert_eq!(engine.seen()[0].1, unknown());
    }
}
