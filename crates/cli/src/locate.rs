//! Finding `lexicon.bin` when no path is given. The search is the addon's own
//! (`kunchai_ffi::host::find_lexicon`, docs/spec.md, "fcitx5 addon"); only when it finds
//! nothing does the command line also try `data/lexicon.bin` under the current directory, so
//! that a fresh build in the repository is found without installing it.

use std::path::{Path, PathBuf};

use kunchai_ffi::host::{Env, find_lexicon_where, lexicon_search_path};

/// Where `kunchai-lexgen build` writes the lexicon, relative to the repository root.
const IN_REPOSITORY: &str = "data/lexicon.bin";

/// The lexicon to load: what the addon would load, else `data/lexicon.bin` if `is_file`
/// accepts it. `env` looks up an environment variable. The error lists every place tried.
pub fn find(
    env: &dyn Fn(&str) -> Option<String>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    let env = Env::from_fn(env);
    let data_home = env.data_home();
    if let Ok(found) = find_lexicon_where(None, data_home.as_deref(), &env, is_file) {
        return Ok(found);
    }
    if is_file(Path::new(IN_REPOSITORY)) {
        return Ok(PathBuf::from(IN_REPOSITORY));
    }
    let mut message = String::from(
        "no lexicon found: build one with `cargo run --release -p kunchai-lexgen -- build`, \
         or pass `--lexicon <path>`\nlooked for:",
    );
    let places = lexicon_search_path(data_home.as_deref(), &env);
    for place in places
        .iter()
        .map(|p| p.as_path())
        .chain([Path::new(IN_REPOSITORY)])
    {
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

    /// The order the addon searches in, with every place present.
    #[test]
    fn the_search_is_the_addons_then_the_repository() {
        let env = env_of(&[
            ("XDG_DATA_HOME", "/home/u/data"),
            ("HOME", "/home/u"),
            ("XDG_DATA_DIRS", "/opt/share:/usr/share"),
        ]);
        let order = [
            "/home/u/data/kunchai/lexicon.bin",
            "/opt/share/kunchai/lexicon.bin",
            "/usr/share/kunchai/lexicon.bin",
            "data/lexicon.bin",
        ];
        for (at, expected) in order.iter().enumerate() {
            let present = |path: &Path| order[at..].iter().any(|p| path == Path::new(p));
            assert_eq!(find(&env, &present), Ok(PathBuf::from(expected)));
        }
    }

    /// cli-1: `$KUNCHAI_LEXICON` names the file, as in the addon: a missing one is not
    /// skipped in favour of another lexicon.
    #[test]
    fn kunchai_lexicon_is_used_even_when_missing_as_the_addon_does() {
        let env = env_of(&[("KUNCHAI_LEXICON", "/tmp/missing.bin"), ("HOME", "/home/u")]);
        let everything = |_: &Path| true;
        let nothing = |_: &Path| false;
        assert_eq!(
            find(&env, &everything),
            Ok(PathBuf::from("/tmp/missing.bin"))
        );
        assert_eq!(find(&env, &nothing), Ok(PathBuf::from("/tmp/missing.bin")));
    }

    #[test]
    fn empty_values_count_as_unset_and_relative_data_directories_are_ignored() {
        let env = env_of(&[
            ("KUNCHAI_LEXICON", ""),
            ("XDG_DATA_HOME", "relative/data"),
            ("HOME", "/home/u"),
            ("XDG_DATA_DIRS", "also/relative::/srv/share"),
        ]);
        let message = find(&env, &|_| false).unwrap_err();
        assert!(
            message.ends_with(
                "looked for:\n  /home/u/.local/share/kunchai/lexicon.bin\n  \
                 /srv/share/kunchai/lexicon.bin\n  data/lexicon.bin"
            ),
            "{message}"
        );
    }

    #[test]
    fn finding_nothing_says_how_to_get_a_lexicon() {
        let env = env_of(&[]);
        let message = find(&env, &|_| false).unwrap_err();
        assert!(message.contains("--lexicon"), "{message}");
        assert!(
            message.contains("/usr/share/kunchai/lexicon.bin"),
            "{message}"
        );
    }
}
