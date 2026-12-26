use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedTheme {
    pub css: String,
    pub properties: BTreeMap<String, String>,
    pub stripped_count: usize,
    pub stripped_reasons: Vec<String>,
}

pub const MAX_THEME_CSS_BYTES: usize = 64 * 1024;

/// Sanitizes plugin `style.css`, keeping ONLY `--cr-*` custom property declarations inside
/// `:root` or `.cr-theme` blocks, and stripping `@import`, `@font-face`, `url(...)`, escapes, and raw selectors.
pub fn sanitize_theme_css(raw_css: &str) -> SanitizedTheme {
    if raw_css.len() > MAX_THEME_CSS_BYTES {
        return SanitizedTheme {
            css: String::new(),
            properties: BTreeMap::new(),
            stripped_count: 1,
            stripped_reasons: vec![format!("theme CSS exceeds max size ({MAX_THEME_CSS_BYTES} bytes)")],
        };
    }
    let no_comments = strip_css_comments(raw_css);
    let bytes = no_comments.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    let mut out_blocks: Vec<String> = Vec::new();
    let mut properties: BTreeMap<String, String> = BTreeMap::new();
    let mut stripped_reasons: Vec<String> = Vec::new();

    while i < len {
        // Skip whitespace
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        // At-rules (`@import`, `@font-face`, `@media`, etc.)
        if bytes[i] == b'@' {
            let start = i;
            let end = skip_at_rule(&no_comments, i);
            let snippet = preview(&no_comments[start..end]);
            stripped_reasons.push(format!("stripped at-rule: {snippet}"));
            i = end;
            continue;
        }

        // Read selector up to `{`
        let sel_start = i;
        while i < len && bytes[i] != b'{' && bytes[i] != b';' {
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                i = skip_quoted(&no_comments, i);
            } else {
                i += 1;
            }
        }
        if i >= len {
            break;
        }
        if bytes[i] == b';' {
            let snippet = preview(&no_comments[sel_start..=i]);
            stripped_reasons.push(format!("stripped stray statement: {snippet}"));
            i += 1;
            continue;
        }

        let raw_selector = no_comments[sel_start..i].trim();
        let body_start = i + 1;
        let body_end = find_matching_brace(&no_comments, i);
        if body_end >= len {
            stripped_reasons.push("stripped unclosed block".to_string());
            break;
        }
        let raw_body = &no_comments[body_start..body_end];
        i = (body_end + 1).min(len);

        let allowed_selectors: Vec<&str> = raw_selector
            .split(',')
            .map(str::trim)
            .filter(|s| *s == ":root" || *s == ".cr-theme")
            .collect();

        if allowed_selectors.is_empty() {
            stripped_reasons.push(format!(
                "stripped disallowed selector: {}",
                preview(raw_selector)
            ));
            continue;
        }

        let mut kept_decls: Vec<String> = Vec::new();
        for decl in split_declarations(raw_body) {
            let decl = decl.trim();
            if decl.is_empty() {
                continue;
            }
            let Some((prop, val)) = decl.split_once(':') else {
                stripped_reasons.push(format!("stripped malformed declaration: {}", preview(decl)));
                continue;
            };
            let prop = prop.trim();
            let val = val.trim();

            if !is_allowed_cr_var(prop) {
                stripped_reasons.push(format!("stripped non---cr-* property: {prop}"));
                continue;
            }
            if contains_forbidden_value(val) {
                stripped_reasons.push(format!(
                    "stripped unsafe value for {prop}: {}",
                    preview(val)
                ));
                continue;
            }
            if val.is_empty() {
                stripped_reasons.push(format!("stripped empty value for {prop}"));
                continue;
            }

            properties.insert(prop.to_string(), val.to_string());
            kept_decls.push(format!("  {prop}: {val};"));
        }

        if !kept_decls.is_empty() {
            out_blocks.push(format!(
                "{} {{\n{}\n}}",
                allowed_selectors.join(", "),
                kept_decls.join("\n")
            ));
        }
    }

    SanitizedTheme {
        css: out_blocks.join("\n\n"),
        properties,
        stripped_count: stripped_reasons.len(),
        stripped_reasons,
    }
}

fn is_allowed_cr_var(prop: &str) -> bool {
    let Some(rest) = prop.strip_prefix("--cr-") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn contains_forbidden_value(val: &str) -> bool {
    // Reject CSS backslash escapes (e.g. `\75 rl(...)`), unclosed quotes, and unsafe functions
    if val.contains('\\') {
        return true;
    }
    let mut in_quote: Option<u8> = None;
    for b in val.bytes() {
        match in_quote {
            Some(q) if b == q => in_quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => in_quote = Some(b),
            None => {}
        }
    }
    if in_quote.is_some() {
        return true;
    }
    let lower = val.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    compact.contains("url(")
        || compact.contains("image-set(")
        || compact.contains("-webkit-image-set(")
        || compact.contains("@import")
        || compact.contains("expression(")
        || compact.contains("javascript:")
        || compact.contains("behavior:")
        || compact.contains("-moz-binding:")
        || compact.contains("</style")
        || compact.contains("<script")
        || compact.contains("data:")
}

fn strip_css_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let end = skip_quoted(input, i);
            out.push_str(&input[i..end]);
            i = end;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push(' ');
        } else {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn skip_quoted(input: &str, start: usize) -> usize {
    let bytes = input.as_bytes();
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn skip_at_rule(input: &str, start: usize) -> usize {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            i = skip_quoted(input, i);
        } else if bytes[i] == b';' {
            return i + 1;
        } else if bytes[i] == b'{' {
            let end = find_matching_brace(input, i);
            return (end + 1).min(bytes.len());
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn find_matching_brace(input: &str, open_idx: usize) -> usize {
    let bytes = input.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            i = skip_quoted(input, i);
        } else if bytes[i] == b'{' {
            depth += 1;
            i += 1;
        } else if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return i;
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn split_declarations(body: &str) -> Vec<&str> {
    let bytes = body.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut paren_depth = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            i = skip_quoted(body, i);
        } else if bytes[i] == b'(' {
            paren_depth += 1;
            i += 1;
        } else if bytes[i] == b')' {
            paren_depth = paren_depth.saturating_sub(1);
            i += 1;
        } else if bytes[i] == b';' && paren_depth == 0 {
            parts.push(&body[start..i]);
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < body.len() {
        parts.push(&body[start..]);
    }
    parts
}

fn preview(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= 48 {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(45).collect();
        format!("{head}...")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_css_sanitizer_blocks_escapes_image_set_and_unclosed_blocks() {
        let css = r#"
          :root {
            --cr-ok: #112233;
            --cr-esc: \75 rl("https://evil.example/x");
            --cr-img: image-set("a.png" 1x);
            --cr-wimg: -webkit-image-set("a.png" 1x);
            --cr-data: data:image/svg+xml;base64,PHN2Zz4=;
          }
          :root { --cr-unq: "unclosed; }
          :root { --cr-unclosed: #fff;
        "#;
        let out = sanitize_theme_css(css);
        assert_eq!(out.properties.get("--cr-ok").map(String::as_str), Some("#112233"));
        assert_eq!(out.properties.len(), 1);
        assert!(out.stripped_count >= 5);
        assert!(sanitize_theme_css(&" ".repeat(MAX_THEME_CSS_BYTES + 1)).stripped_count > 0);
    }
}
