//! Reading `eval/gold.tsv`, the evaluation set (docs/spec.md, "Evaluation").
//!
//! The file is UTF-8 with three tab-separated fields per line: the header line (`HEADER`), then
//! one case per line. A line that breaks a rule is an error with its line number; nothing is
//! skipped.

use core::fmt;
use kunchai_core::convert::MAX_BUFFER;
use std::collections::HashMap;

/// The first line of the file.
pub const HEADER: &str = "latin\tthai\ttags";

/// How a case counts towards the gates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateClass {
    /// One of the user's own examples: has to be the first candidate.
    User,
    /// Has to pass: counted in the `must` percentages.
    Must,
    /// A slip or a hard case: tracked, not gated.
    Stretch,
}

impl GateClass {
    pub const ALL: [GateClass; 3] = [GateClass::User, GateClass::Must, GateClass::Stretch];

    /// The tag as written in the file.
    pub const fn tag(self) -> &'static str {
        match self {
            GateClass::User => "user",
            GateClass::Must => "must",
            GateClass::Stretch => "stretch",
        }
    }
}

/// What sort of text a case is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Word,
    Phrase,
    Particle,
    Name,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Word, Kind::Phrase, Kind::Particle, Kind::Name];

    /// The tag as written in the file.
    pub const fn tag(self) -> &'static str {
        match self {
            Kind::Word => "word",
            Kind::Phrase => "phrase",
            Kind::Particle => "particle",
            Kind::Name => "name",
        }
    }
}

/// One line of the evaluation set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Case {
    /// The line of the file it is on, counting the header as line 1.
    pub line: usize,
    /// What is typed: one or more buffers separated by single spaces.
    pub latin: String,
    /// What should come out: as many pieces as `latin`, separated by single spaces.
    pub thai: String,
    pub class: GateClass,
    pub kind: Kind,
}

/// A line of the file that breaks a rule.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GoldError {
    /// The line of the file, counting the header as line 1.
    pub line: usize,
    pub problem: String,
}

impl fmt::Display for GoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.problem)
    }
}

/// Reads the evaluation set. Returns every case, or every problem found: a file with one bad
/// line gives no cases.
pub fn parse(text: &str) -> Result<Vec<Case>, Vec<GoldError>> {
    let mut cases: Vec<Case> = Vec::new();
    let mut errors = Vec::new();
    let mut first_use: HashMap<String, usize> = HashMap::new();

    let mut lines = text
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line));
    match lines.next() {
        Some((_, HEADER)) => {}
        Some((line, other)) => errors.push(GoldError {
            line,
            problem: format!("the first line must be the header `{HEADER}`, found `{other}`"),
        }),
        None => errors.push(GoldError {
            line: 1,
            problem: format!("the file is empty; it must start with the header `{HEADER}`"),
        }),
    }

    for (line, content) in lines {
        let case = match parse_line(line, content) {
            Ok(case) => case,
            Err(problem) => {
                errors.push(GoldError { line, problem });
                continue;
            }
        };
        // Typing is case-insensitive, so two lines that differ only in case are the same input.
        match first_use.get(&case.latin.to_ascii_lowercase()) {
            None => {
                first_use.insert(case.latin.to_ascii_lowercase(), cases.len());
            }
            Some(&index) => {
                let earlier = &cases[index];
                if earlier.thai == case.thai {
                    errors.push(GoldError {
                        line,
                        problem: format!("repeats line {}", earlier.line),
                    });
                } else if earlier.class != GateClass::Stretch || case.class != GateClass::Stretch {
                    errors.push(GoldError {
                        line,
                        problem: format!(
                            "`{}` is also on line {} with a different expected text; both cannot be first, so both lines must be tagged `stretch`",
                            case.latin, earlier.line
                        ),
                    });
                }
            }
        }
        cases.push(case);
    }

    if errors.is_empty() {
        Ok(cases)
    } else {
        Err(errors)
    }
}

fn parse_line(line: usize, content: &str) -> Result<Case, String> {
    let fields: Vec<&str> = content.split('\t').collect();
    let [latin, thai, tags] = fields[..] else {
        return Err(format!(
            "expected 3 tab-separated fields (latin, thai, tags), found {}",
            fields.len()
        ));
    };

    let latin_pieces = pieces(latin, "latin")?;
    let thai_pieces = pieces(thai, "thai")?;
    for piece in &latin_pieces {
        if let Some(bad) = piece
            .chars()
            .find(|c| !c.is_ascii_alphabetic() && *c != '\'')
        {
            return Err(format!(
                "the latin side may hold only ASCII letters, apostrophes and spaces, found `{bad}`"
            ));
        }
        if piece.len() > MAX_BUFFER {
            return Err(format!(
                "`{piece}` is {} letters; a buffer holds at most {MAX_BUFFER}",
                piece.len()
            ));
        }
    }
    for piece in &thai_pieces {
        if let Some(bad) = piece.chars().find(|c| !is_thai_letter(*c)) {
            return Err(format!(
                "the thai side may hold only Thai letters and marks and spaces, found `{bad}` (U+{:04X})",
                bad as u32
            ));
        }
    }
    if latin_pieces.len() != thai_pieces.len() {
        return Err(format!(
            "the latin side has {} space-separated pieces and the thai side has {}",
            latin_pieces.len(),
            thai_pieces.len()
        ));
    }

    let (class, kind) = parse_tags(tags)?;
    Ok(Case {
        line,
        latin: latin.to_string(),
        thai: thai.to_string(),
        class,
        kind,
    })
}

/// Splits one side of a case on single spaces, refusing an empty side or an empty piece.
fn pieces<'a>(side: &'a str, name: &str) -> Result<Vec<&'a str>, String> {
    if side.is_empty() {
        return Err(format!("the {name} side is empty"));
    }
    let pieces: Vec<&str> = side.split(' ').collect();
    if pieces.iter().any(|piece| piece.is_empty()) {
        return Err(format!(
            "the {name} side has a space at its start or end, or two spaces in a row"
        ));
    }
    Ok(pieces)
}

/// True for the Thai consonants, vowels and marks a word is written with. Thai digits, the
/// baht sign and `ๆ` are not: the engine never produces them.
fn is_thai_letter(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E40}'..='\u{0E45}' | '\u{0E47}'..='\u{0E4E}')
}

fn parse_tags(tags: &str) -> Result<(GateClass, Kind), String> {
    let mut classes = Vec::new();
    let mut kinds = Vec::new();
    for tag in tags.split(',') {
        if let Some(class) = GateClass::ALL.iter().find(|class| class.tag() == tag) {
            classes.push(*class);
        } else if let Some(kind) = Kind::ALL.iter().find(|kind| kind.tag() == tag) {
            kinds.push(*kind);
        } else {
            return Err(format!(
                "unknown tag `{tag}`; tags are user, must, stretch and word, phrase, particle, name, separated by commas"
            ));
        }
    }
    let [class] = classes[..] else {
        return Err(format!(
            "needs exactly one of user, must, stretch; found {}",
            classes.len()
        ));
    };
    let [kind] = kinds[..] else {
        return Err(format!(
            "needs exactly one of word, phrase, particle, name; found {}",
            kinds.len()
        ));
    };
    Ok((class, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gold(lines: &[&str]) -> String {
        let mut text = String::from(HEADER);
        for line in lines {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text
    }

    /// The problems `parse` reports for one data line, which is line 2 of its file.
    fn problems(line: &str) -> Vec<GoldError> {
        parse(&gold(&[line])).expect_err("the line should be refused")
    }

    #[test]
    fn reads_cases_with_their_line_numbers() {
        let cases = parse(&gold(&[
            "kon\tคน\tuser,word",
            "pai nai ma\tไป ไหน มา\tphrase,must",
            "mai'ao\tไม่เอา\tstretch,phrase",
            "Chiangmai\tเชียงใหม่\tmust,name",
            "krub\tครับ\tmust,particle",
        ]))
        .unwrap();
        assert_eq!(cases.len(), 5);
        assert_eq!(
            cases[1],
            Case {
                line: 3,
                latin: "pai nai ma".into(),
                thai: "ไป ไหน มา".into(),
                class: GateClass::Must,
                kind: Kind::Phrase,
            }
        );
        assert_eq!(cases[0].class, GateClass::User);
        assert_eq!(cases[2].class, GateClass::Stretch);
        assert_eq!(cases[3].kind, Kind::Name);
        assert_eq!(cases[4].kind, Kind::Particle);
    }

    #[test]
    fn a_missing_or_wrong_header_is_reported() {
        let errors = parse("kon\tคน\tuser,word\n").unwrap_err();
        assert_eq!(errors[0].line, 1);
        assert!(errors[0].problem.contains("header"), "{}", errors[0]);
        let errors = parse("").unwrap_err();
        assert_eq!(errors[0].line, 1);
        assert!(errors[0].problem.contains("empty"), "{}", errors[0]);
    }

    #[test]
    fn every_bad_line_is_reported_with_its_number() {
        let errors = parse(&gold(&[
            "kon\tคน\tuser,word",
            "narak\tน่ารัก",
            "krai\tใคร\tmust,word",
            "",
            "kin\tกิน\tmust,verb",
        ]))
        .unwrap_err();
        let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, [3, 5, 6]);
        assert!(errors[0].problem.contains("found 2"), "{}", errors[0]);
        assert!(errors[1].problem.contains("found 1"), "{}", errors[1]);
        assert!(errors[2].problem.contains("`verb`"), "{}", errors[2]);
        assert_eq!(
            errors[2].to_string(),
            format!("line 6: {}", errors[2].problem)
        );
    }

    #[test]
    fn a_line_needs_exactly_one_gate_class_and_one_kind() {
        for (line, wanted) in [
            (
                "kon\tคน\tword",
                "exactly one of user, must, stretch; found 0",
            ),
            (
                "kon\tคน\tuser,must,word",
                "exactly one of user, must, stretch; found 2",
            ),
            (
                "kon\tคน\tmust",
                "exactly one of word, phrase, particle, name; found 0",
            ),
            (
                "kon\tคน\tmust,word,name",
                "exactly one of word, phrase, particle, name; found 2",
            ),
            ("kon\tคน\tmust, word", "unknown tag ` word`"),
            ("kon\tคน\t", "unknown tag ``"),
        ] {
            let errors = problems(line);
            assert_eq!(errors.len(), 1, "{line}");
            assert_eq!(errors[0].line, 2);
            assert!(errors[0].problem.contains(wanted), "{line}: {}", errors[0]);
        }
    }

    #[test]
    fn both_sides_need_the_same_number_of_pieces() {
        let errors = problems("pai nai\tไปไหน\tmust,phrase");
        assert!(
            errors[0].problem.contains("has 2") && errors[0].problem.contains("has 1"),
            "{}",
            errors[0]
        );
        for line in [
            "pai  nai\tไป ไหน\tmust,phrase",
            " pai\tไป\tmust,word",
            "pai\tไป \tmust,word",
            "\tไป\tmust,word",
            "pai\t\tmust,word",
        ] {
            assert_eq!(problems(line).len(), 1, "{line}");
        }
    }

    #[test]
    fn the_latin_side_is_letters_apostrophes_and_spaces() {
        for line in [
            "kon2\tคน\tmust,word",
            "kon-dee\tคนดี\tmust,word",
            "kön\tคน\tmust,word",
            "คน\tคน\tmust,word",
        ] {
            let errors = problems(line);
            assert!(errors[0].problem.contains("latin side"), "{}", errors[0]);
        }
        let long = format!("{}\tคน\tmust,word", "k".repeat(MAX_BUFFER + 1));
        assert!(problems(&long)[0].problem.contains("at most"));
        let longest = format!("{}\tคน\tmust,word", "k".repeat(MAX_BUFFER));
        assert!(parse(&gold(&[&longest])).is_ok());
    }

    #[test]
    fn the_thai_side_is_thai_letters_and_spaces() {
        for line in [
            "kon\tkon\tmust,word",
            "kon\tคน1\tmust,word",
            "kon\tคน๑\tmust,word",
            "makmak\tมากๆ\tmust,word",
            "kon\tคน.\tmust,word",
            "baht\t฿\tmust,word",
        ] {
            let errors = problems(line);
            assert!(errors[0].problem.contains("thai side"), "{}", errors[0]);
        }
    }

    #[test]
    fn the_same_latin_twice_is_allowed_only_between_stretch_lines() {
        let both_stretch = gold(&["kao\tเขา\tstretch,word", "kao\tข้าว\tstretch,word"]);
        assert_eq!(parse(&both_stretch).unwrap().len(), 2);

        let one_must = gold(&["kao\tเขา\tmust,word", "KAO\tข้าว\tstretch,word"]);
        let errors = parse(&one_must).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 3);
        assert!(errors[0].problem.contains("line 2"), "{}", errors[0]);

        let repeated = gold(&["kao\tเขา\tstretch,word", "kao\tเขา\tstretch,word"]);
        let errors = parse(&repeated).unwrap_err();
        assert_eq!(errors[0].problem, "repeats line 2");
    }
}
