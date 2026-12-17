//! The snapshot file format: UTF-8, one header line, then one row per line, fields separated
//! by tabs, every line ending in LF, rows sorted in byte order.

use std::fs::File;
use std::io::Write;

/// True when `word` is made only of Thai letters, vowels, tone marks and signs:
/// U+0E01–U+0E3A and U+0E40–U+0E4E, without ฯ (U+0E2F) or ๆ (U+0E46). Thai digits, spaces,
/// dots and Latin letters are all outside it.
pub fn is_thai_word(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|c| {
            matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E40}'..='\u{0E4E}') && c != 'ฯ' && c != 'ๆ'
        })
}

/// The snapshot as text: the header, then `rows` sorted and with exact repeats removed.
pub fn render(header: &str, mut rows: Vec<String>) -> String {
    rows.sort();
    rows.dedup();
    let mut out = String::with_capacity(rows.iter().map(|r| r.len() + 1).sum::<usize>() + 64);
    out.push_str(header);
    out.push('\n');
    for row in &rows {
        out.push_str(row);
        out.push('\n');
    }
    out
}

/// Writes `text` to `path`, naming the path in any error.
pub fn write(path: &str, text: &[u8]) -> Result<(), String> {
    File::create(path)
        .and_then(|mut file| file.write_all(text))
        .map_err(|e| format!("cannot write {path}: {e}"))
}

/// Reads a whole file as UTF-8, naming the path in any error.
pub fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// The rows of a snapshot, each split into exactly `header`'s number of fields. `name` is used
/// in error messages. Fails if the first line is not `header` or a row has the wrong number of
/// fields.
pub fn parse<'a>(name: &str, text: &'a str, header: &str) -> Result<Vec<Vec<&'a str>>, String> {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    if first != header {
        return Err(format!(
            "{name}: the header is `{first}`, expected `{header}`"
        ));
    }
    let width = header.split('\t').count();
    let mut rows = Vec::new();
    for (number, line) in lines.enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != width {
            return Err(format!(
                "{name}: line {}: {} fields, expected {width}",
                number + 2,
                fields.len()
            ));
        }
        rows.push(fields);
    }
    Ok(rows)
}

/// Reads a count field: a decimal number.
pub fn count(name: &str, field: &str) -> Result<u64, String> {
    field
        .parse()
        .map_err(|_| format!("{name}: `{field}` is not a count"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thai_words_only() {
        assert!(is_thai_word("น้ำ"));
        assert!(is_thai_word("คุณแม่"));
        for not in ["", "ฯลฯ", "ต่างๆ", "ทีวี 3", "ok", "พ.ศ", "๑๒", "ก ข"]
        {
            assert!(!is_thai_word(not), "{not}");
        }
    }

    #[test]
    fn render_sorts_and_dedups() {
        let rows = vec!["b\t1".to_string(), "a\t2".to_string(), "b\t1".to_string()];
        assert_eq!(render("w\tn", rows), "w\tn\na\t2\nb\t1\n");
    }

    #[test]
    fn parse_checks_header_and_width() {
        assert_eq!(
            parse("t", "w\tn\na\t2\n", "w\tn").unwrap(),
            vec![vec!["a", "2"]]
        );
        assert!(parse("t", "x\tn\na\t2\n", "w\tn").is_err());
        assert!(parse("t", "w\tn\na\n", "w\tn").is_err());
        assert!(parse("t", "", "w\tn").is_err());
        assert_eq!(count("t", "12"), Ok(12));
        assert!(count("t", "x").is_err());
    }
}
