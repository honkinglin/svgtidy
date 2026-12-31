use crate::plugins::collections::{find_used_ids, node_has_used_id};
use crate::plugins::util::{animated_ids, is_animated};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

pub struct RemoveHiddenElems;

impl Plugin for RemoveHiddenElems {
    fn apply(&self, doc: &mut Document) {
        let mut used_ids = HashSet::new();
        for node in &doc.root {
            find_used_ids(node, &mut used_ids);
        }
        let animated = animated_ids(&doc.root);
        // The root stays, even with display="none": the output has to be an SVG.
        for node in &mut doc.root {
            if let Node::Element(root) = node {
                remove_hidden_elems_from_nodes(root, &used_ids, &animated);
            }
        }
    }
}

fn remove_hidden_elems_from_nodes(
    parent: &mut Element,
    used_ids: &HashSet<String>,
    animated: &HashSet<String>,
) {
    // <switch> picks its first matching child, visible or not.
    if parent.name != "switch" {
        parent
            .children
            .retain(|node| !should_remove_node(node, used_ids, animated));
    }

    for node in &mut parent.children {
        if let Node::Element(elem) = node {
            remove_hidden_elems_from_nodes(elem, used_ids, animated);
        }
    }
}

fn should_remove_node(node: &Node, used_ids: &HashSet<String>, animated: &HashSet<String>) -> bool {
    let Node::Element(elem) = node else {
        return false;
    };

    // An animation can make the element visible.
    if node_has_used_id(node, used_ids) || is_animated(elem, animated) {
        return false;
    }

    if elem
        .attributes
        .get("display")
        .is_some_and(|value| value == "none")
    {
        return true;
    }

    if elem.name == "circle" && elem.attributes.get("r").is_some_and(|value| is_zero(value)) {
        return true;
    }

    if elem.name == "rect"
        && (elem
            .attributes
            .get("width")
            .is_some_and(|value| is_zero(value))
            || elem
                .attributes
                .get("height")
                .is_some_and(|value| is_zero(value)))
    {
        return true;
    }

    false
}

fn is_zero(value: &str) -> bool {
    matches!(value, "0" | "0px" | "0pt" | "0em")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_hidden() {
        let input = "<svg><rect display=\"none\"/><g>visible</g></svg>";
        let expected = "<svg><g>visible</g></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_opacity_zero() {
        let input = "<svg><circle opacity=\"0\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_remove_zero_size() {
        let input = "<svg><rect width=\"0\" height=\"10\"/><circle r=\"0\"/></svg>";
        let expected = "<svg/>";

        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);
        let output = printer::print(&doc);
        assert_eq!(output, expected);
    }

    #[test]
    fn test_keep_referenced_hidden_node() {
        let input =
            "<svg><defs><g id=\"icon\" display=\"none\"><path d=\"M0 0L1 1\"/></g></defs><use href=\"#icon\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_referenced_zero_size_shape() {
        let input = "<svg><defs><rect id=\"shape\" width=\"0\" height=\"10\"/></defs><use href=\"#shape\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }
}
