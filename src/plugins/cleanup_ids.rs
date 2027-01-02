use crate::plugins::collections::{
    find_all_ids, find_external_ids, find_used_ids, hash_references, is_idref_list_attr,
    timing_reference,
};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::collections::{HashMap, HashSet};

/// Shortens the ids that are used, and removes the others.
#[derive(Debug, Clone)]
pub struct CleanupIds {
    /// Remove ids that nothing refers to.
    pub remove: bool,
    /// Give the others short names.
    pub minify: bool,
    /// Keep these ids as they are.
    pub preserve: HashSet<String>,
    /// Keep ids that start with one of these.
    pub preserve_prefixes: Vec<String>,
}

impl Default for CleanupIds {
    fn default() -> Self {
        Self {
            remove: true,
            minify: true,
            preserve: HashSet::new(),
            preserve_prefixes: Vec::new(),
        }
    }
}

impl CleanupIds {
    fn is_preserved(&self, id: &str) -> bool {
        let has_prefix = |prefix: &String| id.starts_with(prefix.as_str());
        self.preserve.contains(id) || self.preserve_prefixes.iter().any(has_prefix)
    }
}

impl Plugin for CleanupIds {
    fn apply(&self, doc: &mut Document) {
        // References in stylesheets, or with escapes (`url(#\62 c)`), would not be renamed.
        if has_style_or_escapes(&doc.root) {
            return;
        }

        let mut used_ids = HashSet::new();
        for node in &doc.root {
            find_used_ids(node, &mut used_ids);
        }

        // Symbols nothing here uses are there for other files (sprite sheets): keep their ids
        // as they are. Symbols used inside the document can be renamed like any other id.
        let mut external_ids = HashSet::new();
        find_external_ids(&doc.root, &mut external_ids);
        external_ids.retain(|id| !used_ids.contains(id));
        used_ids.extend(external_ids.iter().cloned());

        let mut all_ids = HashSet::new();
        find_all_ids(&doc.root, &mut all_ids);

        for id in &all_ids {
            if self.is_preserved(id) {
                external_ids.insert(id.clone());
                used_ids.insert(id.clone());
            } else if !self.remove {
                used_ids.insert(id.clone());
            }
        }

        let rename_map = if self.minify {
            build_rename_map(&doc.root, &used_ids, &external_ids, &all_ids)
        } else {
            HashMap::new()
        };

        cleanup_ids_in_nodes(&mut doc.root, &used_ids, &rename_map);
    }
}

fn cleanup_ids_in_nodes(
    nodes: &mut Vec<Node>,
    used_ids: &HashSet<String>,
    rename_map: &HashMap<String, String>,
) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if let Some(id) = elem.attributes.get("id").cloned() {
                if !used_ids.contains(&id) {
                    elem.attributes.shift_remove("id");
                } else if let Some(new_id) = rename_map.get(&id) {
                    elem.attributes.insert("id".to_string(), new_id.clone());
                }
            }

            for (key, value) in elem.attributes.iter_mut() {
                if key == "id" {
                    continue;
                }
                *value = rewrite_attr_value(key, value, rename_map);
            }

            cleanup_ids_in_nodes(&mut elem.children, used_ids, rename_map);
        }
    }
}

fn build_rename_map(
    nodes: &[Node],
    used_ids: &HashSet<String>,
    external_ids: &HashSet<String>,
    all_ids: &HashSet<String>,
) -> HashMap<String, String> {
    let mut ordered = Vec::new();
    collect_used_ids_in_order(nodes, used_ids, &mut ordered);

    let mut map = HashMap::new();
    let mut next = 0;
    for id in ordered {
        if external_ids.contains(&id) || looks_like_color(&id) {
            continue;
        }
        // Never hand out a name that already exists in the document: an id that is kept as
        // it is would otherwise end up shared by two elements.
        let mut candidate = short_id(next);
        while all_ids.contains(&candidate) {
            next += 1;
            candidate = short_id(next);
        }
        if candidate.len() < id.len() {
            map.insert(id, candidate);
            next += 1;
        }
    }
    map
}

/// `fill="#fad"` would be renamed together with an id `fad`.
fn looks_like_color(id: &str) -> bool {
    matches!(id.len(), 3 | 4 | 6 | 8) && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn collect_used_ids_in_order(nodes: &[Node], used_ids: &HashSet<String>, out: &mut Vec<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if let Some(id) = elem.attributes.get("id") {
                if used_ids.contains(id) && !out.contains(id) {
                    out.push(id.clone());
                }
            }

            collect_used_ids_in_order(&elem.children, used_ids, out);
        }
    }
}

fn short_id(mut index: usize) -> String {
    const ALPHABET: &[u8; 26] = b"abcdefghijklmnopqrstuvwxyz";
    let mut out = String::new();

    loop {
        out.insert(0, ALPHABET[index % 26] as char);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }

    out
}

fn has_style_or_escapes(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(elem) => {
            elem.local_name() == "style"
                || elem
                    .attributes
                    .values()
                    .any(|v| v.contains('\\') && v.contains('#'))
                || has_style_or_escapes(&elem.children)
        }
        _ => false,
    })
}

fn rewrite_attr_value(key: &str, value: &str, rename_map: &HashMap<String, String>) -> String {
    if rename_map.is_empty() {
        return value.to_string();
    }

    if is_idref_list_attr(key) {
        let new_id = |id| rename_map.get(id).map_or(id, String::as_str);
        let ids: Vec<&str> = value.split_whitespace().map(new_id).collect();
        return ids.join(" ");
    }

    if matches!(key, "begin" | "end") {
        return rewrite_timing_refs(value, rename_map);
    }

    let mut rewritten = String::with_capacity(value.len());
    let mut copied = 0;
    for range in hash_references(value) {
        if let Some(new_id) = rename_map.get(&value[range.clone()]) {
            rewritten.push_str(&value[copied..range.start]);
            rewritten.push_str(new_id);
            copied = range.end;
        }
    }
    rewritten.push_str(&value[copied..]);
    rewritten
}

fn rewrite_timing_refs(value: &str, rename_map: &HashMap<String, String>) -> String {
    value
        .split(';')
        .map(|part| {
            let trimmed = part.trim();
            if let Some(id) = timing_reference(trimmed) {
                if let Some(new_id) = rename_map.get(id) {
                    return format!("{new_id}{}", &trimmed[id.len()..]);
                }
            }
            trimmed.to_string()
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_cleanup_unused_ids() {
        let input = "<svg><rect id=\"unused\"/><rect id=\"used\"/><use href=\"#used\"/></svg>";
        let expected = "<svg><rect/><rect id=\"a\"/><use href=\"#a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_ids_with_escaped_references() {
        let input = r#"<svg><linearGradient id="grad"/><rect style="fill:url(#gr\61 d)"/></svg>"#;
        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_cleanup_ids_url_ref() {
        let input = "<svg><linearGradient id=\"grad\"/><rect fill=\"url(#grad)\"/></svg>";
        let expected = "<svg><linearGradient id=\"a\"/><rect fill=\"url(#a)\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_cleanup_ids_preserve_aria_idrefs() {
        let input = "<svg><title id=\"title\">Name</title><rect aria-labelledby=\"title\"/></svg>";
        let expected = "<svg><title id=\"a\">Name</title><rect aria-labelledby=\"a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_cleanup_ids_preserve_begin_refs() {
        let input = "<svg><path id=\"p\"/><animate href=\"#p\" begin=\"p.end\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, input);
    }

    #[test]
    fn test_cleanup_ids_skip_renaming_when_style_element_exists() {
        let input = "<svg><style>#hero{fill:red}</style><path id=\"hero\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_cleanup_ids_keeps_symbol_ids_for_sprite_sheets() {
        let input = "<svg><symbol id=\"icon-home\"><path/></symbol><linearGradient id=\"gradient\"/><rect fill=\"url(#gradient)\"/></svg>";
        let expected = "<svg><symbol id=\"icon-home\"><path/></symbol><linearGradient id=\"a\"/><rect fill=\"url(#a)\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_cleanup_ids_renames_symbols_used_in_the_document() {
        let input =
            "<svg><symbol id=\"long-icon\"><path/></symbol><use href=\"#long-icon\"/></svg>";
        let expected = "<svg><symbol id=\"a\"><path/></symbol><use href=\"#a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_cleanup_ids_never_creates_duplicate_ids() {
        let input = "<svg><linearGradient id=\"b\"/><linearGradient id=\"cc\"/><rect fill=\"url(#b)\"/><rect fill=\"url(#cc)\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CleanupIds::default().apply(&mut doc);
        let output = printer::print(&doc);
        assert_eq!(output.matches("id=\"b\"").count(), 1, "{output}");
        assert!(output.contains("fill=\"url(#b)\""), "{output}");
    }
}
