use crate::plugins::util::{animated_ids, has_element, may_have_url};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

/// Pushes a group's `transform` down onto its only child, so that collapseGroups can remove the
/// group. Follows SVGO's rules for when this keeps rendering unchanged. Groups with several
/// children keep their transform: copying it to each child would make the file larger.
pub struct MoveGroupAttrsToElems;

impl Plugin for MoveGroupAttrsToElems {
    fn apply(&self, doc: &mut Document) {
        // A rule for the group or the child could win over an attribute at its new place.
        if has_element(&doc.root, "style") {
            return;
        }
        let animated = animated_ids(&doc.root);
        process_nodes(&mut doc.root, &animated);
    }
}

/// Children that can take the group's transform. Basic shapes are included because this runs
/// before convertShapeToPath.
fn accepts_transform(name: &str) -> bool {
    matches!(
        name,
        "g" | "path" | "text" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
    )
}

fn has_css_transform(elem: &Element) -> bool {
    elem.attributes.contains_key("transform-origin")
        || elem
            .attributes
            .get("style")
            .is_some_and(|style| style.contains("transform"))
}

fn can_move_transform(group: &Element, animated: &HashSet<String>) -> bool {
    if group.children.is_empty() || !group.attributes.contains_key("transform") {
        return false;
    }

    // clip-path, mask, filter, url() paints and markers are resolved in the group's coordinate
    // system, so the transform has to stay where they can see it.
    if group.attributes.values().any(|value| may_have_url(value)) {
        return false;
    }

    // transform-origin belongs to the transform next to it, and a transform in CSS replaces the
    // attribute.
    if has_css_transform(group) {
        return false;
    }

    // An animateTransform elsewhere may target the group's own transform.
    if group
        .attributes
        .get("id")
        .is_some_and(|id| animated.contains(id))
    {
        return false;
    }

    // Exactly one child, a graphics element that takes a transform. A child with an id may be
    // drawn again by <use>, which would not see the group's transform. Whitespace between tags
    // does not count.
    let mut elements = 0;
    for child in &group.children {
        match child {
            Node::Element(child) => {
                if !accepts_transform(&child.name)
                    || child.attributes.contains_key("id")
                    || has_css_transform(child)
                {
                    return false;
                }
                elements += 1;
            }
            Node::Text(text) if text.trim().is_empty() => {}
            _ => return false,
        }
    }
    elements == 1
}

fn process_nodes(nodes: &mut [Node], animated: &HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if elem.name == "g" && can_move_transform(elem, animated) {
                if let Some(group_transform) = elem.attributes.shift_remove("transform") {
                    for child in &mut elem.children {
                        if let Node::Element(child) = child {
                            // The group's transform applies first, so it goes in front.
                            match child.attributes.get_mut("transform") {
                                Some(own) => *own = format!("{} {}", group_transform, own),
                                None => {
                                    child
                                        .attributes
                                        .insert("transform".to_string(), group_transform.clone());
                                }
                            }
                        }
                    }
                }
            }

            process_nodes(&mut elem.children, animated);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_move_transform_to_only_child() {
        // Whitespace between tags does not block the move.
        let input = "<svg><g transform=\"scale(2)\">\n  <rect width=\"10\"/>\n</g></svg>";
        let expected = "<svg><g>\n  <rect width=\"10\" transform=\"scale(2)\"/>\n</g></svg>";
        // Note: CollapseGroups would later remove the empty <g>

        let mut doc = parser::parse(input).unwrap();
        MoveGroupAttrsToElems.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_transform_on_groups_with_several_children() {
        // Copying the transform to every child would make the output larger.
        let input = "<svg><g transform=\"scale(2)\"><rect width=\"10\"/><circle/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        MoveGroupAttrsToElems.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_concat_transform() {
        let input = "<svg><g transform=\"translate(10)\"><rect transform=\"scale(2)\"/></g></svg>";
        let expected = "<svg><g><rect transform=\"translate(10) scale(2)\"/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        MoveGroupAttrsToElems.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_group_transform_with_text_child() {
        let input = "<svg><g transform=\"translate(10)\">label<rect/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        MoveGroupAttrsToElems.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_transform_on_groups_with_references() {
        for input in [
            "<svg><g transform=\"translate(5)\" clip-path=\"url(#c)\"><rect/></g></svg>",
            "<svg><g transform=\"translate(5)\" mask=\"url(#m)\"><rect/></g></svg>",
            "<svg><g transform=\"scale(2)\" filter=\"url(#f)\"><rect/></g></svg>",
            "<svg><g transform=\"scale(2)\" fill=\"url(#g)\"><rect/></g></svg>",
            "<svg><g transform=\"scale(2)\" fill=\"URL(#g)\"><rect/></g></svg>",
            "<svg><g transform=\"scale(2)\" style=\"filter:url(#f)\"><rect/></g></svg>",
        ] {
            let mut doc = parser::parse(input).unwrap();
            MoveGroupAttrsToElems.apply(&mut doc);
            assert_eq!(printer::print(&doc), input);
        }
    }

    #[test]
    fn test_keep_transform_when_child_has_id() {
        let input = "<svg><g transform=\"scale(2)\"><rect id=\"r\"/></g><use href=\"#r\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        MoveGroupAttrsToElems.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_transform_with_animation_or_non_graphics_children() {
        for input in [
            "<svg><g transform=\"scale(2)\"><rect/><animateTransform attributeName=\"transform\"/></g></svg>",
            "<svg><g transform=\"scale(2)\"><title>t</title><rect/></g></svg>",
            "<svg><g id=\"g\" transform=\"scale(2)\"><rect/></g><animateTransform href=\"#g\" attributeName=\"transform\"/></svg>",
        ] {
            let mut doc = parser::parse(input).unwrap();
            MoveGroupAttrsToElems.apply(&mut doc);
            assert_eq!(printer::print(&doc), input);
        }
    }
}
