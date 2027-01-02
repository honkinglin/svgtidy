use crate::tree::Node;
use std::collections::HashSet;

pub fn find_used_ids(node: &Node, used_ids: &mut HashSet<String>) {
    match node {
        Node::Element(elem) => {
            // Check all attributes for references
            for (key, value) in &elem.attributes {
                extract_ids_from_attr(key, value, used_ids);
            }

            // Rules of a stylesheet may refer to ids, too: `.a{fill:url(#b)}`. Colors and selectors
            // look similar; at worst they keep an element that could be removed.
            if elem.local_name() == "style" {
                for child in &elem.children {
                    if let Node::Text(css) | Node::Cdata(css) = child {
                        add_hash_references(css, used_ids);
                    }
                }
            }

            // Recurse
            for child in &elem.children {
                find_used_ids(child, used_ids);
            }
        }
        _ => {}
    }
}

/// Ids of `<symbol>` elements, which may be referenced from outside the document.
///
/// A `<symbol>` is only ever drawn through `<use>`, so a symbol with an id that nothing in the
/// document uses is meant to be referenced from another file (`icons.svg#home` in an SVG
/// sprite sheet). Callers combine this with the ids used inside the document.
pub fn find_external_ids(nodes: &[Node], ids: &mut HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if elem.name == "symbol" {
                if let Some(id) = elem.attributes.get("id") {
                    ids.insert(id.clone());
                }
            }
            find_external_ids(&elem.children, ids);
        }
    }
}

/// Every id in the document.
pub fn find_all_ids(nodes: &[Node], ids: &mut HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if let Some(id) = elem.attributes.get("id") {
                ids.insert(id.clone());
            }
            find_all_ids(&elem.children, ids);
        }
    }
}

pub fn node_has_used_id(node: &Node, used_ids: &HashSet<String>) -> bool {
    match node {
        Node::Element(elem) => {
            if elem
                .attributes
                .get("id")
                .is_some_and(|id| used_ids.contains(id))
            {
                return true;
            }

            elem.children
                .iter()
                .any(|child| node_has_used_id(child, used_ids))
        }
        _ => false,
    }
}

/// True for attributes that hold a list of ids without `#`.
pub fn is_idref_list_attr(name: &str) -> bool {
    matches!(
        name,
        "aria-labelledby"
            | "aria-describedby"
            | "aria-owns"
            | "aria-controls"
            | "aria-flowto"
            | "aria-activedescendant"
    )
}

/// Finds the `#id` references in a value such as `#id`, `url(#id)` or `url("#id")`, as byte
/// ranges of the ids. Colors look the same and are included.
pub fn hash_references(value: &str) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut pos = 0;
    while let Some(hash) = value[pos..].find('#') {
        let start = pos + hash + 1;
        let end = value[start..]
            .find(|c: char| c.is_whitespace() || "\"'(),;#".contains(c))
            .map_or(value.len(), |len| start + len);
        ranges.push(start..end);
        pos = end;
    }
    ranges
}

/// The id in one part of a `begin` or `end` list, such as `button` in `button.click+1s`.
pub fn timing_reference(part: &str) -> Option<&str> {
    let (id, event) = part.trim().split_once('.')?;
    // `.5s` and `1.5s` are times.
    let is_id = !id.is_empty() && event.starts_with(|c: char| c.is_ascii_alphabetic());
    is_id.then_some(id)
}

fn add_hash_references(value: &str, used_ids: &mut HashSet<String>) {
    used_ids.extend(
        hash_references(value)
            .into_iter()
            .map(|range| value[range].to_string()),
    );
    if value.contains('\\') {
        let value = unescape_css(value);
        used_ids.extend(
            hash_references(&value)
                .into_iter()
                .map(|range| value[range].to_string()),
        );
    }
}

/// Replaces the escapes of CSS: `\62 c` and `\bc` with a code point, `\.` with the character.
fn unescape_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut code = None;
        for _ in 0..6 {
            let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) else {
                break;
            };
            code = Some(code.unwrap_or(0) * 16 + digit);
            chars.next();
        }
        if let Some(code) = code {
            out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
            // One space ends the number.
            chars.next_if(|c| c.is_ascii_whitespace());
        } else {
            out.extend(chars.next());
        }
    }
    out
}

fn extract_ids_from_attr(key: &str, value: &str, used_ids: &mut HashSet<String>) {
    add_hash_references(value, used_ids);

    if is_idref_list_attr(key) {
        used_ids.extend(value.split_whitespace().map(str::to_string));
    }
    if matches!(key, "begin" | "end") {
        let references = value.split(';').filter_map(timing_reference);
        used_ids.extend(references.map(str::to_string));
    }
}
