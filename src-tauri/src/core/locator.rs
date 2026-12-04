//! Client Log location (spec 0001, "Client Log" > "Location"), pure parts.
//!
//! Order: the config override, if it exists; otherwise every Steam library
//! listed in `steamapps\libraryfolders.vdf` (and the Steam folder itself).
//! Registry and file-system access are passed in, so this module is testable.

use std::path::{Path, PathBuf};

/// Where the Client Log lives inside a Steam library.
pub const CLIENT_LOG_IN_LIBRARY: &str = r"steamapps\common\Path of Exile 2\logs\Client.txt";
/// Where Steam lists its libraries, relative to the Steam folder.
pub const LIBRARY_FOLDERS_VDF: &str = r"steamapps\libraryfolders.vdf";

/// Extracts every library `"path"` value from a `libraryfolders.vdf` text.
/// VDF strings escape backslashes (`"D:\\SteamLibrary"`), which are unescaped.
pub fn parse_library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let tokens = quoted_tokens(line);
            match tokens.as_slice() {
                [key, value, ..] if key.eq_ignore_ascii_case("path") && !value.is_empty() => {
                    Some(PathBuf::from(value))
                }
                _ => None,
            }
        })
        .collect()
}

/// The quoted strings on one VDF line, unescaped (`\\` -> `\`, `\"` -> `"`).
fn quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        loop {
            match chars.next() {
                None => return tokens, // unterminated: drop it
                Some('"') => break,
                Some('\\') => match chars.next() {
                    Some('n') => token.push('\n'),
                    Some('t') => token.push('\t'),
                    Some(other) => token.push(other),
                    None => return tokens,
                },
                Some(other) => token.push(other),
            }
        }
        tokens.push(token);
    }
    tokens
}

/// Candidate Client Log paths for a Steam install: the Steam folder itself,
/// then each library from the vdf, without duplicates (compared
/// case-insensitively, separators normalised, as on Windows).
pub fn steam_candidates(steam_path: &Path, vdf: Option<&str>) -> Vec<PathBuf> {
    let mut libraries = vec![steam_path.to_path_buf()];
    if let Some(vdf) = vdf {
        libraries.extend(parse_library_paths(vdf));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for lib in libraries {
        let key = lib
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(lib.join(CLIENT_LOG_IN_LIBRARY));
    }
    out
}

/// Locates the Client Log. `steam_path` is the registry's `SteamPath`;
/// `read_to_string` and `exists` abstract the file system.
pub fn locate(
    config_override: Option<&Path>,
    steam_path: Option<&Path>,
    read_to_string: impl Fn(&Path) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(p) = config_override {
        if exists(p) {
            return Some(p.to_path_buf());
        }
    }
    let steam = steam_path?;
    let vdf = read_to_string(&steam.join(LIBRARY_FOLDERS_VDF));
    steam_candidates(steam, vdf.as_deref())
        .into_iter()
        .find(|p| exists(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VDF: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"contentid"		"1234567890"
		"totalsize"		"0"
		"apps"
		{
			"228980"		"512102318"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"label"		""
		"apps"
		{
			"2694490"		"123456789"
		}
	}
}
"#;

    #[test]
    fn parses_library_paths_with_escaped_backslashes() {
        assert_eq!(
            parse_library_paths(SAMPLE_VDF),
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
    }

    #[test]
    fn empty_or_garbage_vdf_has_no_paths() {
        assert!(parse_library_paths("").is_empty());
        assert!(parse_library_paths("\"path\"").is_empty());
        assert!(parse_library_paths("\"path\" \"unterminated").is_empty());
    }

    #[test]
    fn escaped_quote_inside_value() {
        assert_eq!(quoted_tokens(r#""a\"b"  "c""#), vec!["a\"b", "c"]);
    }

    #[test]
    fn candidates_dedupe_steam_folder_listed_in_vdf() {
        // Registry form: lower case with forward slashes.
        let c = steam_candidates(Path::new("c:/program files (x86)/steam"), Some(SAMPLE_VDF));
        assert_eq!(c.len(), 2);
        assert!(c[1].starts_with(r"D:\SteamLibrary"));
        assert!(c[1].ends_with(CLIENT_LOG_IN_LIBRARY));
    }

    #[test]
    fn locate_finds_the_library_that_has_the_log() {
        let steam = Path::new(r"C:\Steam");
        let want = PathBuf::from(r"D:\SteamLibrary").join(CLIENT_LOG_IN_LIBRARY);
        let found = locate(
            None,
            Some(steam),
            |p| (p == steam.join(LIBRARY_FOLDERS_VDF)).then(|| SAMPLE_VDF.to_string()),
            |p| p == want,
        );
        assert_eq!(found, Some(want));
    }

    #[test]
    fn locate_prefers_existing_config_override() {
        let over = Path::new(r"E:\custom\Client.txt");
        let found = locate(Some(over), Some(Path::new(r"C:\Steam")), |_| None, |_| true);
        assert_eq!(found.as_deref(), Some(over));
    }

    #[test]
    fn locate_falls_back_when_override_is_missing() {
        let steam = Path::new(r"C:\Steam");
        let want = steam.join(CLIENT_LOG_IN_LIBRARY);
        let found = locate(Some(Path::new(r"E:\nope.txt")), Some(steam), |_| None, |p| p == want);
        assert_eq!(found, Some(want));
    }

    #[test]
    fn locate_without_steam_or_log_is_none() {
        assert_eq!(locate(None, None, |_| None, |_| true), None);
        assert_eq!(
            locate(None, Some(Path::new(r"C:\Steam")), |_| Some(SAMPLE_VDF.into()), |_| false),
            None
        );
    }
}
