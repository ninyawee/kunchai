//! Finding `lexicon.bin` when no path is given: the same places the fcitx5 addon looks
//! (docs/spec.md, "fcitx5 addon"), then `data/lexicon.bin` under the current directory so
//! that a fresh build in the repository is found without installing it.

use std::path::{Path, PathBuf};

/// The lexicon's path below a data directory.
const INSTALLED: &str = "kunchai/lexicon.bin";

/// Where `kunchai-lexgen build` writes the lexicon, relative to the repository root.
const IN_REPOSITORY: &str = "data/lexicon.bin";

/// What `$XDG_DATA_DIRS` means when it is not set.
const DEFAULT_DATA_DIRS: &str = "/usr/local/share:/usr/share";

/// The places a lexicon may be, in the order they are tried, each once. `env` looks up an
/// environment variable; an empty value counts as not set, and a relative data directory is
/// ignored, as the XDG base directory specification says.
pub fn candidates(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    let mut places = Vec::new();

    if let Some(path) = set("KUNCHAI_LEXICON") {
        places.push(PathBuf::from(path));
    }

    let data_home = set("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".local/share")));
    if let Some(dir) = data_home {
        places.push(dir.join(INSTALLED));
    }

    let data_dirs = set("XDG_DATA_DIRS").unwrap_or_else(|| DEFAULT_DATA_DIRS.to_string());
    for dir in data_dirs.split(':').map(Path::new) {
        if dir.is_absolute() {
            places.push(dir.join(INSTALLED));
        }
    }

    places.push(PathBuf::from(IN_REPOSITORY));

    let mut once = Vec::new();
    for place in places {
        if !once.contains(&place) {
            once.push(place);
        }
    }
    once
}

/// The first of `candidates` that `is_file` accepts. The error lists every place tried.
pub fn find(
    env: &dyn Fn(&str) -> Option<String>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    let places = candidates(env);
    if let Some(found) = places.iter().find(|place| is_file(place)) {
        return Ok(found.clone());
    }
    let mut message = String::from(
        "no lexicon found: build one with `cargo run --release -p kunchai-lexgen -- build`, or pass `--lexicon <path>`\nlooked for:",
    );
    for place in &places {
        message.push_str(&format!("\n  {}", place.display()));
    }
    Err(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    }

    fn shown(places: &[PathBuf]) -> Vec<String> {
        places.iter().map(|p| p.display().to_string()).collect()
    }

    #[test]
    fn the_search_order_is_variable_then_user_then_system_then_repository() {
        let env = env_of(&[
            ("KUNCHAI_LEXICON", "/tmp/mine.bin"),
            ("XDG_DATA_HOME", "/home/u/data"),
            ("HOME", "/home/u"),
            ("XDG_DATA_DIRS", "/opt/share:/usr/share"),
        ]);
        assert_eq!(
            shown(&candidates(&env)),
            [
                "/tmp/mine.bin",
                "/home/u/data/kunchai/lexicon.bin",
                "/opt/share/kunchai/lexicon.bin",
                "/usr/share/kunchai/lexicon.bin",
                "data/lexicon.bin",
            ]
        );
    }

    #[test]
    fn unset_variables_fall_back_to_the_xdg_defaults() {
        let env = env_of(&[("HOME", "/home/u")]);
        assert_eq!(
            shown(&candidates(&env)),
            [
                "/home/u/.local/share/kunchai/lexicon.bin",
                "/usr/local/share/kunchai/lexicon.bin",
                "/usr/share/kunchai/lexicon.bin",
                "data/lexicon.bin",
            ]
        );
    }

    #[test]
    fn empty_values_count_as_unset_and_relative_data_directories_are_ignored() {
        let env = env_of(&[
            ("KUNCHAI_LEXICON", ""),
            ("XDG_DATA_HOME", "relative/data"),
            ("HOME", "/home/u"),
            ("XDG_DATA_DIRS", "also/relative::/srv/share"),
        ]);
        assert_eq!(
            shown(&candidates(&env)),
            [
                "/home/u/.local/share/kunchai/lexicon.bin",
                "/srv/share/kunchai/lexicon.bin",
                "data/lexicon.bin",
            ]
        );
    }

    #[test]
    fn a_place_named_twice_is_tried_once() {
        let env = env_of(&[
            ("KUNCHAI_LEXICON", "/usr/share/kunchai/lexicon.bin"),
            ("XDG_DATA_HOME", "/usr/share"),
            (
                "XDG_DATA_DIRS",
                "/usr/share:/opt/share:/usr/share:/opt/share",
            ),
        ]);
        assert_eq!(
            shown(&candidates(&env)),
            [
                "/usr/share/kunchai/lexicon.bin",
                "/opt/share/kunchai/lexicon.bin",
                "data/lexicon.bin",
            ]
        );
    }

    #[test]
    fn with_no_home_at_all_only_system_and_repository_are_tried() {
        let env = env_of(&[]);
        assert_eq!(
            shown(&candidates(&env)),
            [
                "/usr/local/share/kunchai/lexicon.bin",
                "/usr/share/kunchai/lexicon.bin",
                "data/lexicon.bin",
            ]
        );
    }

    #[test]
    fn the_first_place_that_exists_wins() {
        let env = env_of(&[("KUNCHAI_LEXICON", "/tmp/missing.bin"), ("HOME", "/home/u")]);
        let exists = |path: &Path| path.starts_with("/usr") || path == Path::new(IN_REPOSITORY);
        assert_eq!(
            find(&env, &exists),
            Ok(PathBuf::from("/usr/local/share/kunchai/lexicon.bin"))
        );
        let only_repository = |path: &Path| path == Path::new(IN_REPOSITORY);
        assert_eq!(
            find(&env, &only_repository),
            Ok(PathBuf::from("data/lexicon.bin"))
        );
    }

    #[test]
    fn finding_nothing_lists_every_place_tried() {
        let env = env_of(&[("KUNCHAI_LEXICON", "/tmp/missing.bin"), ("HOME", "/home/u")]);
        let message = find(&env, &|_| false).unwrap_err();
        for place in candidates(&env) {
            assert!(message.contains(&place.display().to_string()), "{message}");
        }
        assert!(message.contains("--lexicon"), "{message}");
    }
}
