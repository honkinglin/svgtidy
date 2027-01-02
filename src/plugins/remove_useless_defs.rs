use crate::plugins::collections::{find_external_ids, find_used_ids, node_has_used_id};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::collections::HashSet;

pub struct RemoveUselessDefs;

impl Plugin for RemoveUselessDefs {
    fn apply(&self, doc: &mut Document) {
        let mut used_ids = HashSet::new();
        for node in &doc.root {
            find_used_ids(node, &mut used_ids);
        }
        // Symbols with ids may be used from other files (sprite sheets).
        find_external_ids(&doc.root, &mut used_ids);

        remove_useless_defs_in_nodes(&mut doc.root, &used_ids);
    }
}

fn remove_useless_defs_in_nodes(nodes: &mut Vec<Node>, used_ids: &HashSet<String>) {
    // 1. Recurse first (to clean nested defs)
    for node in nodes.iter_mut() {
        if let Node::Element(elem) = node {
            remove_useless_defs_in_nodes(&mut elem.children, used_ids);

            // If there is ANY defs element, filter its children now (mutable access)
            if elem.name == "defs" {
                elem.children.retain(|child| match child {
                    // A stylesheet or script in <defs> still applies to the whole document.
                    Node::Element(c) if matches!(c.name.as_str(), "style" | "script") => true,
                    Node::Element(_) => node_has_used_id(child, used_ids),
                    _ => false,
                });
            }
        }
    }

    // 2. Remove empty defs (retain)
    nodes.retain(|node| {
        if let Node::Element(elem) = node {
            if elem.name == "defs" && elem.children.is_empty() {
                return false;
            }
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_useless_defs() {
        let input =
            "<svg><defs><rect id=\"unused\"/><rect id=\"used\"/></defs><use href=\"#used\"/></svg>";
        let expected = "<svg><defs><rect id=\"used\"/></defs><use href=\"#used\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_style_and_script_in_defs() {
        let input = "<svg><defs><style>.a{fill:red}</style><script>x()</script><rect id=\"unused\"/></defs><rect class=\"a\"/></svg>";
        let expected = "<svg><defs><style>.a{fill:red}</style><script>x()</script></defs><rect class=\"a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_ids_used_in_stylesheet() {
        for url in [
            "url(#a)",
            "url('#a')",
            "url(\"#a\")",
            "url( #a )",
            "URL(#a)",
            "url(#\\61)",
            "url(#\\61 )",
            "url(\\#a)",
        ] {
            let input = format!(
                "<svg><defs><linearGradient id=\"a\"/><style>.x{{fill:{url}}}</style></defs></svg>"
            );
            let mut doc = parser::parse(&input).unwrap();
            RemoveUselessDefs.apply(&mut doc);
            assert!(printer::print(&doc).contains("linearGradient"), "{url}");
        }
    }

    #[test]
    fn test_keep_symbols_with_ids_for_sprite_sheets() {
        let input = "<svg><defs><symbol id=\"icon-home\"><path/></symbol><symbol><path/></symbol></defs></svg>";
        let expected = "<svg><defs><symbol id=\"icon-home\"><path/></symbol></defs></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_empty_defs() {
        let input = "<svg><defs><rect id=\"unused\"/></defs></svg>";
        let expected = "<svg/>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        let output = printer::print(&doc);
        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_defs_container_when_nested_child_is_used() {
        let input = "<svg><defs><g><path id=\"used\"/></g></defs><use href=\"#used\"/></svg>";
        let expected = "<svg><defs><g><path id=\"used\"/></g></defs><use href=\"#used\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        let output = printer::print(&doc);
        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_defs_when_aria_uses_nested_id() {
        let input =
            "<svg><defs><g><title id=\"title\">T</title></g></defs><rect aria-labelledby=\"title\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessDefs.apply(&mut doc);
        let output = printer::print(&doc);
        assert!(output.contains("<defs><g><title id=\"title\">T</title></g></defs>"));
    }
}
