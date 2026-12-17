//! Flag parsing shared by every command: `--name value` or `--name=value`, each flag at most
//! once, nothing positional.

use std::collections::BTreeMap;

pub struct Flags {
    values: BTreeMap<String, String>,
}

impl Flags {
    /// Reads `args`, accepting only the flags in `known`.
    pub fn parse(args: &[String], known: &[&str]) -> Result<Flags, String> {
        let mut values = BTreeMap::new();
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let (name, value) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, value.to_string()),
                _ if arg.starts_with("--") => {
                    let value = rest
                        .next()
                        .ok_or_else(|| format!("`{arg}` needs a value"))?;
                    (arg.as_str(), value.clone())
                }
                _ => return Err(format!("unexpected argument `{arg}`")),
            };
            if !known.contains(&name) {
                return Err(format!(
                    "unknown flag `{name}`; this command takes {}",
                    known.join(", ")
                ));
            }
            if values.insert(name.to_string(), value).is_some() {
                return Err(format!("`{name}` given twice"));
            }
        }
        Ok(Flags { values })
    }

    pub fn required(&self, name: &str) -> Result<&str, String> {
        self.values
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("missing `{name} <value>`"))
    }

    /// The flag's value, or `default` when it was not given.
    pub fn or<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.values.get(name).map(String::as_str).unwrap_or(default)
    }

    /// The flag's value as a whole number, or `default` when it was not given.
    pub fn number(&self, name: &str, default: u64) -> Result<u64, String> {
        match self.values.get(name) {
            None => Ok(default),
            Some(value) => value
                .parse()
                .map_err(|_| format!("`{name}` takes a whole number, not `{value}`")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_both_flag_forms() {
        let flags = Flags::parse(&strings(&["--en", "a", "--th=b"]), &["--en", "--th"]).unwrap();
        assert_eq!(flags.required("--en"), Ok("a"));
        assert_eq!(flags.required("--th"), Ok("b"));
    }

    #[test]
    fn refuses_unknown_repeated_and_missing() {
        let known = ["--en"];
        assert!(Flags::parse(&strings(&["--xx", "a"]), &known).is_err());
        assert!(Flags::parse(&strings(&["--en", "a", "--en", "b"]), &known).is_err());
        assert!(Flags::parse(&strings(&["--en"]), &known).is_err());
        assert!(Flags::parse(&strings(&["loose"]), &known).is_err());
        let empty = Flags::parse(&[], &known).unwrap();
        assert!(empty.required("--en").is_err());
    }

    #[test]
    fn defaults_and_numbers() {
        let known = ["--min", "--out"];
        let flags = Flags::parse(&strings(&["--min", "7"]), &known).unwrap();
        assert_eq!(flags.number("--min", 3), Ok(7));
        assert_eq!(flags.or("--out", "x.bin"), "x.bin");
        let empty = Flags::parse(&[], &known).unwrap();
        assert_eq!(empty.number("--min", 3), Ok(3));
        let bad = Flags::parse(&strings(&["--min", "many"]), &known).unwrap();
        assert!(bad.number("--min", 3).is_err());
    }
}
