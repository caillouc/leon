//! A name from outside (a skill's header, a repository's file) that Leon
//! uses as one folder or file name: it must never lead out of the folder
//! it is joined to.

/// `name` is one path part on every system: not empty, not `.` or `..`,
/// without `/`, `\` or `:`. On Windows `C:` names a drive, and
/// `Path::join("C:")` replaces the whole path.
#[must_use]
pub fn is_one_path_part(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}

#[cfg(test)]
mod tests {
    use super::is_one_path_part;

    #[test]
    fn only_a_single_plain_part_passes() {
        for (name, one) in [
            ("pdf", true),
            ("release.v2", true),
            ("..hidden", true),
            ("", false),
            (".", false),
            ("..", false),
            ("../escape", false),
            ("a/b", false),
            ("a\\b", false),
            ("C:", false),
            ("C:x", false),
            ("x:y", false),
        ] {
            assert_eq!(is_one_path_part(name), one, "{name:?}");
        }
    }
}
