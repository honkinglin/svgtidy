use crate::plugins::collections::{find_used_ids, node_has_used_id};
use crate::plugins::util::stylesheet_may_set;
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::collections::HashSet;

pub struct RemoveEmptyContainers;

impl Plugin for RemoveEmptyContainers {
    fn apply(&self, doc: &mut Document) {
        let mut used_ids = HashSet::new();
        for node in &doc.root {
            find_used_ids(node, &mut used_ids);
        }
        let css_sets_filter = stylesheet_may_set(&doc.root, &["filter"]);
        process_nodes(&mut doc.root, "", &used_ids, css_sets_filter);
    }
}

fn process_nodes(
    nodes: &mut Vec<Node>,
    parent: &str,
    used_ids: &HashSet<String>,
    css_sets_filter: bool,
) {
    for node in nodes.iter_mut() {
        if let Node::Element(elem) = node {
            process_nodes(&mut elem.children, &elem.name, used_ids, css_sets_filter);
        }
    }

    // An empty group can still be the child that <switch> picks.
    if parent == "switch" {
        return;
    }

    nodes.retain(|node| {
        let Node::Element(elem) = node else {
            return true;
        };
        let has_filter = (css_sets_filter && elem.name == "g")
            || elem.attributes.contains_key("filter")
            || elem
                .attributes
                .get("style")
                .is_some_and(|style| style.contains("filter"));

        // An empty element still matters when something refers to it (an empty mask hides
        // everything, an empty pattern can take its content from another one) or when it has a
        // filter, which can draw without any input.
        !is_empty_container(&elem.name)
            || !elem.children.is_empty()
            || has_filter
            || node_has_used_id(node, used_ids)
    });
}

fn is_empty_container(name: &str) -> bool {
    matches!(
        name,
        "defs" | "g" | "marker" | "mask" | "missing-glyph" | "pattern" | "switch" | "symbol"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_keep_empty_g_with_filter_from_stylesheet() {
        let input = "<svg><style>.a{filter:url(#f)}</style><g class=\"a\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyContainers.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_remove_empty_g() {
        let input = "<svg><g/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyContainers.apply(&mut doc);

        assert_eq!(printer::print(&doc), "<svg/>");
    }

    #[test]
    fn test_remove_empty_defs() {
        let input = "<svg><defs/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyContainers.apply(&mut doc);

        assert_eq!(printer::print(&doc), "<svg/>");
    }

    #[test]
    fn test_remove_nested_empty_groups() {
        let input = "<svg><g><g/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyContainers.apply(&mut doc);

        assert_eq!(printer::print(&doc), "<svg/>");
    }

    #[test]
    fn test_keep_filled() {
        let input = "<svg><g><rect/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyContainers.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }
}
