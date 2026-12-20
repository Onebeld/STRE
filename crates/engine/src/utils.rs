use ahash::RandomState;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub type FxHasher = ahash::AHasher;
pub type FxBuildHasher = RandomState;
pub type FxHashMap<K, V> = HashMap<K, V, RandomState>;
pub type FxHashSet<K> = HashSet<K, RandomState>;

/// Calculates the relative path to the `.package` file relative to `base_path`.
#[must_use]
pub fn make_relative_package_path(package_path: &Path, base_path: Option<&Path>) -> String {
    let rel = match base_path {
        Some(base) => package_path.strip_prefix(base).unwrap_or(package_path),
        None => package_path,
    };

    rel.to_string_lossy().replace('\\', "/")
}

/// Collapses consecutive dashes (`--`) into a single dash (`-`).
/// Used to sanitize strings before embedding them into XML comments (XML forbids `--` inside comments).
#[must_use]
pub fn collapse_double_dashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_dash = false;
    for c in s.chars() {
        if c == '-' {
            if !prev_dash {
                out.push(c);
            }
            prev_dash = true;
        } else {
            out.push(c);
            prev_dash = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_collapse_double_dashes() {
        assert_eq!(collapse_double_dashes("abc--def---ghi"), "abc-def-ghi");
        assert_eq!(collapse_double_dashes("no dashes"), "no dashes");
        assert_eq!(
            collapse_double_dashes("--leading--trailing--"),
            "-leading-trailing-"
        );
    }
}
