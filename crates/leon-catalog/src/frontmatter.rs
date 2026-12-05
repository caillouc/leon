//! The small part of YAML frontmatter agent files use: `key: value` lines,
//! optional quotes, and folded (`>`) or literal (`|`) multi-line values.

use std::collections::HashMap;

/// Splits a file into its frontmatter fields and its body.
pub(crate) fn split(text: &str) -> (HashMap<String, String>, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (HashMap::new(), text);
    };
    let Some((header, body)) = closing(rest) else {
        return (HashMap::new(), text);
    };
    (fields(header), body)
}

/// Finds a closing `---` delimiter, which must occupy a whole line.
fn closing(rest: &str) -> Option<(&str, &str)> {
    let mut start = 0;
    for line in rest.split_inclusive('\n') {
        let end = start + line.len();
        let line = line.strip_suffix('\n').unwrap_or(line);
        if line.strip_suffix('\r').unwrap_or(line) == "---" {
            return Some((&rest[..start], rest[end..].trim_start_matches(['\r', '\n'])));
        }
        start = end;
    }
    None
}

fn fields(header: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut lines = header.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if line.starts_with([' ', '\t', '-']) {
            continue;
        }
        let value = value.trim();
        let value = if value == ">" || value == "|" || value == ">-" || value == "|-" {
            let mut parts = Vec::new();
            while let Some(next) = lines.peek().filter(|l| l.starts_with([' ', '\t'])) {
                parts.push(next.trim());
                lines.next();
            }
            parts.join(if value.starts_with('>') { " " } else { "\n" })
        } else if value.is_empty() {
            // A block list (`- item` lines): its items, comma-separated.
            let mut items = Vec::new();
            while let Some(item) = lines.peek().and_then(|l| l.trim_start().strip_prefix("- ")) {
                items.push(item.trim().trim_matches(['"', '\'']).to_owned());
                lines.next();
            }
            items.join(", ")
        } else {
            value.trim_matches(['"', '\'']).to_owned()
        };
        out.insert(key.trim().to_owned(), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn reads_simple_and_folded_values() {
        let text = "---\nname: \"coder\"\ndescription: >\n  Writes code\n  carefully.\ntools: Bash, Read\nskills:\n  - map\n  - \"style\"\nother:\n- top\n---\n\nBody text.\n";
        let (fields, body) = split(text);
        assert_eq!(fields["name"], "coder");
        assert_eq!(fields["description"], "Writes code carefully.");
        assert_eq!(fields["tools"], "Bash, Read");
        assert_eq!(fields["skills"], "map, style");
        assert_eq!(fields["other"], "top");
        assert_eq!(body, "Body text.\n");
    }

    #[test]
    fn no_frontmatter_is_all_body() {
        let (fields, body) = split("Just text");
        assert!(fields.is_empty());
        assert_eq!(body, "Just text");
    }

    #[test]
    fn incomplete_and_indented_header_lines_are_ignored() {
        let (fields, body) = split("---\nname: coder\n  ignored: value\n---\nBody");
        assert_eq!(fields.get("name").map(String::as_str), Some("coder"));
        assert_eq!(fields.len(), 1);
        assert_eq!(body, "Body");

        let (fields, body) = split("---\nname: coder");
        assert!(fields.is_empty());
        assert_eq!(body, "---\nname: coder");
    }

    #[test]
    fn closing_marker_is_a_full_line_and_body_keeps_leading_dashes() {
        let (fields, body) = split("---\nname: coder\n---\n---\nBody");
        assert_eq!(fields.get("name").map(String::as_str), Some("coder"));
        assert_eq!(body, "---\nBody");

        let (fields, body) = split("---\nname: coder\n--- is body\n---\nBody");
        assert_eq!(fields.get("name").map(String::as_str), Some("coder"));
        assert_eq!(body, "Body");
    }
}
