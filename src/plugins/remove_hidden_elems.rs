use crate::plugins::collections::{find_used_ids, node_has_used_id};
use crate::plugins::util::{animated_ids, is_animated, style_may_set, stylesheet_may_set};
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
        let context = Context {
            used_ids,
            animated: animated_ids(&doc.root),
            css_sets_display: stylesheet_may_set(&doc.root, &["display"]),
            css_sets_size: stylesheet_may_set(&doc.root, &SIZE),
        };
        // The root stays, even with display="none": the output has to be an SVG.
        for node in &mut doc.root {
            if let Node::Element(root) = node {
                remove_hidden_elems_from_nodes(root, &context);
            }
        }
    }
}

const SIZE: [&str; 3] = ["width", "height", "r"];

struct Context {
    used_ids: HashSet<String>,
    animated: HashSet<String>,
    /// A stylesheet may show what an attribute hides.
    css_sets_display: bool,
    css_sets_size: bool,
}

fn remove_hidden_elems_from_nodes(parent: &mut Element, context: &Context) {
    // <switch> picks its first matching child, visible or not.
    if parent.name != "switch" {
        parent
            .children
            .retain(|node| !should_remove_node(node, context));
    }

    for node in &mut parent.children {
        if let Node::Element(elem) = node {
            remove_hidden_elems_from_nodes(elem, context);
        }
    }
}

fn should_remove_node(node: &Node, context: &Context) -> bool {
    let Node::Element(elem) = node else {
        return false;
    };

    // An animation can make the element visible.
    if node_has_used_id(node, &context.used_ids) || is_animated(elem, &context.animated) {
        return false;
    }

    if elem
        .attributes
        .get("display")
        .is_some_and(|value| value == "none")
        && !context.css_sets_display
        && !style_may_set(elem, &["display"])
    {
        return true;
    }

    if context.css_sets_size || style_may_set(elem, &SIZE) {
        return false;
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
    fn test_keep_what_css_may_show() {
        for input in [
            "<svg><rect display=\"none\" style=\"display:inline\"/></svg>",
            "<svg><rect width=\"0\" style=\"width:5px\"/></svg>",
            "<svg><style>@media screen{.a{display:inline}}</style><g class=\"a\" display=\"none\"/></svg>",
            "<svg><style>.a{fill:red;/* big */ R : 5px}</style><circle class=\"a\" r=\"0\"/></svg>",
        ] {
            let mut doc = parser::parse(input).unwrap();
            RemoveHiddenElems.apply(&mut doc);
            assert_eq!(printer::print(&doc), input);
        }

        let input =
            "<svg><style>.a{stroke-width:2}</style><rect width=\"0\"/><g display=\"none\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        RemoveHiddenElems.apply(&mut doc);
        let expected = "<svg><style>.a{stroke-width:2}</style></svg>";
        assert_eq!(printer::print(&doc), expected);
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
