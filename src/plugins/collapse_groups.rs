use crate::plugins::util::{
    animated_ids, has_element, is_animated, is_inheritable, selectors_depend_on_names,
    selectors_depend_on_structure, stylesheet_selectors,
};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

pub struct CollapseGroups;

impl Plugin for CollapseGroups {
    fn apply(&self, doc: &mut Document) {
        let selectors = stylesheet_selectors(&doc.root);
        if selectors_depend_on_structure(&selectors)
            || selectors_depend_on_names(&selectors, &["g", "*"])
        {
            return;
        }
        let context = Context {
            animated: animated_ids(&doc.root),
            clip_path_uses: clip_path_has_use(&doc.root, false),
            id_selectors: selectors.contains('#'),
            has_stylesheet: has_element(&doc.root, "style"),
        };
        // Pass "svg" as logical parent of roots
        collapse_groups_in_nodes(&mut doc.root, "svg", &context);
    }
}

struct Context {
    animated: HashSet<String>,
    /// Some `<clipPath>` contains a `<use>`, which must not refer to a group.
    clip_path_uses: bool,
    /// `#a path` would not match anymore with the id on the path.
    id_selectors: bool,
    /// A rule could win over an attribute at its new place.
    has_stylesheet: bool,
}

fn clip_path_has_use(nodes: &[Node], in_clip_path: bool) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(elem) => {
            (in_clip_path && elem.name == "use")
                || clip_path_has_use(&elem.children, in_clip_path || elem.name == "clipPath")
        }
        _ => false,
    })
}

fn collapse_groups_in_nodes(nodes: &mut Vec<Node>, parent_name: &str, context: &Context) {
    // 1. Recurse (bottom-up processing)
    for node in nodes.iter_mut() {
        if let Node::Element(elem) = node {
            collapse_groups_in_nodes(&mut elem.children, &elem.name, context);
        }
    }

    // 2. Collapse
    // A group in a <clipPath> is an error and clips nothing; its children would.
    if matches!(parent_name, "switch" | "foreignObject" | "clipPath") {
        return;
    }

    let mut new_nodes = Vec::with_capacity(nodes.len());

    for node in nodes.drain(..) {
        if let Node::Element(mut elem) = node {
            if can_move_group_id_to_child(&elem, context) {
                let id = elem.attributes.shift_remove("id").unwrap();
                let child = elem.children.pop().unwrap();

                if let Node::Element(mut child_elem) = child {
                    child_elem.attributes.insert("id".to_string(), id);
                    new_nodes.push(Node::Element(child_elem));
                }
            } else if let Some(child) = merge_into_child(&elem, context) {
                new_nodes.push(Node::Element(child));
            } else if can_unwrap_group(&elem) {
                new_nodes.extend(elem.children);
            } else {
                new_nodes.push(Node::Element(elem));
            }
        } else {
            new_nodes.push(node);
        }
    }

    *nodes = new_nodes;
}

/// The only child of a group with the attributes of the group, if that looks the same.
fn merge_into_child(group: &Element, context: &Context) -> Option<Element> {
    if context.has_stylesheet || group.name != "g" || group.attributes.is_empty() {
        return None;
    }
    let mut child = None;
    for node in &group.children {
        match node {
            Node::Element(elem) if child.is_none() => child = Some(elem),
            Node::Text(text) if text.trim().is_empty() => {}
            _ => return None,
        }
    }
    let child = child?;
    let takes_attributes = matches!(
        child.name.as_str(),
        "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "text"
    );
    // With an id the child may be used elsewhere, without the group.
    if !takes_attributes
        || child.attributes.contains_key("id")
        || is_animated(group, &context.animated)
        || is_animated(child, &context.animated)
    {
        return None;
    }

    // Effects apply to the result of the transform and the effects of the child.
    let is_effect = |name: &str| matches!(name, "clip-path" | "filter" | "mask" | "opacity");
    let has_effect = child.attributes.keys().any(|name| {
        is_effect(name) || matches!(name.as_str(), "transform" | "transform-origin" | "style")
    });
    let mut merged = child.clone();
    for (name, value) in &group.attributes {
        if is_effect(name) || name == "transform" {
            if has_effect {
                return None;
            }
            merged.attributes.insert(name.clone(), value.clone());
        } else if is_inheritable(name) {
            match child.attributes.get(name) {
                // These refer to the value of the group.
                Some(own) if own == "inherit" || name == "color" || name.starts_with("font") => {
                    return None;
                }
                Some(_) => {}
                None => {
                    merged.attributes.insert(name.clone(), value.clone());
                }
            }
        } else {
            return None;
        }
    }
    Some(merged)
}

fn can_unwrap_group(elem: &crate::tree::Element) -> bool {
    elem.name == "g" && elem.attributes.is_empty() && !has_group_semantic_children(elem)
}

fn can_move_group_id_to_child(elem: &crate::tree::Element, context: &Context) -> bool {
    let is_animated = |id: &String| context.animated.contains(id);
    if context.clip_path_uses
        || context.id_selectors
        || elem.attributes.get("id").is_some_and(is_animated)
    {
        return false;
    }

    if elem.name != "g" || has_group_semantic_children(elem) {
        return false;
    }

    if elem.attributes.len() != 1 || !elem.attributes.contains_key("id") {
        return false;
    }

    if elem.children.len() != 1 {
        return false;
    }

    matches!(
        elem.children.first(),
        Some(Node::Element(child_elem)) if !child_elem.attributes.contains_key("id")
    )
}

fn has_group_semantic_children(elem: &crate::tree::Element) -> bool {
    elem.children.iter().any(|child| {
        matches!(
            child,
            Node::Element(child_elem)
                if matches!(
                    child_elem.name.as_str(),
                    "animate"
                        | "animateColor"
                        | "animateMotion"
                        | "animateTransform"
                        | "desc"
                        | "set"
                        | "title"
                )
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_collapse_group() {
        let input = "<svg><g><rect/></g></svg>";
        let expected = "<svg><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_nested_collapse() {
        let input = "<svg><g><g><rect/></g></g></svg>";
        let expected = "<svg><rect/></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_attr_group() {
        let input = "<svg><g id=\"g1\"><rect/></g></svg>";
        let expected = "<svg><rect id=\"g1\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_group_with_id_when_multiple_children() {
        let input = "<svg><g id=\"g1\"><rect/><circle/></g></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_group_with_id_when_child_already_has_id() {
        let input = "<svg><g id=\"g1\"><rect id=\"child\"/></g></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_multiple_children() {
        let input = "<svg><g><rect/><circle/></g></svg>";
        let expected = "<svg><rect/><circle/></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_group_with_title_child() {
        let input = "<svg><g><title>Label</title><rect/></g></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_group_with_animation_child() {
        let input = "<svg><g><animateTransform attributeName=\"transform\" type=\"scale\" from=\"1\" to=\"2\" dur=\"1s\"/><rect/></g></svg>";
        let mut doc = parser::parse(input).unwrap();
        CollapseGroups.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    fn collapse(content: &str) -> String {
        let mut doc = parser::parse(&format!("<svg>{content}</svg>")).unwrap();
        CollapseGroups.apply(&mut doc);
        let out = printer::print(&doc);
        out["<svg>".len()..out.len() - "</svg>".len()].to_string()
    }

    #[test]
    fn test_moves_attributes_to_an_only_child() {
        for (input, expected) in [
            (
                r#"<g fill="red"><path d="M0 0"/></g>"#,
                r#"<path d="M0 0" fill="red"/>"#,
            ),
            (
                r#"<g fill="red"><path d="M0 0" fill="blue"/></g>"#,
                r#"<path d="M0 0" fill="blue"/>"#,
            ),
            (
                r#"<g filter="url(#f)"><g fill="red"><path d="M0 0"/><path d="M1 1"/></g></g>"#,
                r#"<g fill="red" filter="url(#f)"><path d="M0 0"/><path d="M1 1"/></g>"#,
            ),
            (
                r#"<g opacity=".5" transform="scale(2)"><path d="M0 0"/></g>"#,
                r#"<path d="M0 0" opacity=".5" transform="scale(2)"/>"#,
            ),
        ] {
            assert_eq!(collapse(input), expected);
        }
    }

    #[test]
    fn test_keeps_groups_whose_attributes_mean_something_else_on_the_child() {
        for content in [
            r#"<g opacity=".5"><path d="M0 0" opacity=".5"/></g>"#,
            r#"<g clip-path="url(#c)"><path d="M0 0" transform="scale(2)"/></g>"#,
            r#"<g mask="url(#c)"><path d="M0 0" style="clip-path:url(#c)"/></g>"#,
            r#"<g color="red" fill="currentColor"><path d="M0 0" color="blue"/></g>"#,
            r#"<g font-size="9"><text font-size="2em">a</text></g>"#,
            r#"<g fill="red"><path d="M0 0" id="a"/></g>"#,
            r#"<g fill="red"><path d="M0 0"><set attributeName="fill"/></path></g>"#,
            r#"<g fill="red" class="a"><path d="M0 0"/></g>"#,
            r#"<g fill="red"><title>a</title><path d="M0 0"/></g>"#,
        ] {
            assert_eq!(collapse(content), content);
        }
    }
}
