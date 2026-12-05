//! The small part of YAML frontmatter Markdown files with a header use
//! (agent files, EXT-4; what a Project workspace knows, PW-5): `key: value`
//! lines, optional quotes, and folded (`>`) or literal (`|`) multi-line
//! values.

/// Splits a file into its frontmatter fields, in the file's order, and its
/// body.
pub fn frontmatter(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (Vec::new(), text);
    };
    let Some(end) = rest.find("\n---") else {
        return (Vec::new(), text);
    };
    let header = &rest[..end];
    // The body starts on the line after the closing `---`.
    let body = rest[end + 4..]
        .split_once('\n')
        .map_or("", |(_, body)| body)
        .trim_start_matches(['\r', '\n']);
    (fields(header), body)
}

fn fields(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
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
                items.push(unquote(item.trim()).to_owned());
                lines.next();
            }
            items.join(", ")
        } else {
            unquote(value).to_owned()
        };
        out.push((key.trim().to_owned(), value));
    }
    out
}

/// `value` without the quotes around it, when a pair wraps it.
fn unquote(value: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|q| value.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::frontmatter;

    #[test]
    fn reads_simple_and_folded_values() {
        let text = "---\nname: \"coder\"\nsource: flow \"Retry\"\ndescription: >\n  Writes code\n  carefully.\ntools: Bash, Read\nskills:\n  - map\n  - \"style\"\nother:\n- top\n---\n\nBody text.\n";
        let (fields, body) = frontmatter(text);
        let fields: Vec<(&str, &str)> = fields
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("name", "coder"),
                ("source", "flow \"Retry\""),
                ("description", "Writes code carefully."),
                ("tools", "Bash, Read"),
                ("skills", "map, style"),
                ("other", "top"),
            ]
        );
        assert_eq!(body, "Body text.\n");
    }

    /// A body starting with a list keeps its dash.
    #[test]
    fn the_body_starts_after_the_closing_line() {
        let (_, body) = frontmatter("---\r\nkind: lesson\r\n---\r\n- First item\r\n");
        assert_eq!(body, "- First item\r\n");
    }

    #[test]
    fn no_frontmatter_is_all_body() {
        let (fields, body) = frontmatter("Just text");
        assert_eq!(fields, Vec::new());
        assert_eq!(body, "Just text");
    }
}
