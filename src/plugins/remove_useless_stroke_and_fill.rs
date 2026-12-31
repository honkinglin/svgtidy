use crate::plugins::util::{animated_ids, has_element, is_animated, InheritedProperties};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

pub struct RemoveUselessStrokeAndFill;

impl Plugin for RemoveUselessStrokeAndFill {
    fn apply(&self, doc: &mut Document) {
        let context = Context {
            inherited: InheritedProperties::collect(&doc.root),
            animated: animated_ids(&doc.root),
            has_markers: has_element(&doc.root, "marker"),
            groups_use_bounding_box: group_depends_on_bounding_box(&doc.root),
        };
        process_nodes(&mut doc.root, &context);
    }
}

struct Context {
    inherited: InheritedProperties,
    animated: HashSet<String>,
    /// Shapes without fill and stroke still draw markers, scaled by the stroke width.
    has_markers: bool,
    /// Shapes without fill and stroke still count towards the bounding box that the filter, mask
    /// or clip-path of a group is based on.
    groups_use_bounding_box: bool,
}

fn group_depends_on_bounding_box(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(elem) => {
            let is_group = !elem.children.is_empty() || elem.name == "use";
            let mut effects = ["filter", "mask", "clip-path"].iter();
            let has_effect = effects.any(|name| {
                let style = elem.attributes.get("style");
                elem.attributes.contains_key(*name) || style.is_some_and(|s| s.contains(name))
            });
            (is_group && has_effect) || group_depends_on_bounding_box(&elem.children)
        }
        _ => false,
    })
}

fn process_nodes(nodes: &mut Vec<Node>, context: &Context) {
    nodes.retain(|node| match node {
        Node::Element(elem) => !is_unpainted(elem, context),
        _ => true,
    });

    for node in nodes {
        if let Node::Element(elem) = node {
            // The shapes in a <clipPath> clip whether or not they are painted.
            if elem.name == "clipPath" {
                continue;
            }
            cleanup_paint_attrs(elem, context);
            process_nodes(&mut elem.children, context);
        }
    }
}

fn is_shape(elem: &Element) -> bool {
    matches!(
        elem.name.as_str(),
        "rect" | "circle" | "ellipse" | "line" | "polygon" | "polyline" | "path"
    )
}

/// True if CSS or an animation may override the attributes looked at here.
fn may_be_overridden(elem: &Element, context: &Context) -> bool {
    context.inherited.has_stylesheet()
        || is_animated(elem, &context.animated)
        || elem
            .attributes
            .get("style")
            .is_some_and(|style| style.contains("fill") || style.contains("stroke"))
}

fn is_unpainted(elem: &Element, context: &Context) -> bool {
    is_shape(elem)
        && (is_explicit_none(elem, "stroke") || has_zero_stroke_width(elem))
        && is_explicit_none(elem, "fill")
        && !context.has_markers
        && !context.groups_use_bounding_box
        && !elem.attributes.contains_key("id")
        && !elem.attributes.contains_key("filter")
        && !may_be_overridden(elem, context)
}

fn cleanup_paint_attrs(elem: &mut Element, context: &Context) {
    // Only for shapes: on a group these apply to children, which may have a stroke of their own.
    if !is_shape(elem) || context.has_markers || may_be_overridden(elem, context) {
        return;
    }

    let stroke_none = is_explicit_none(elem, "stroke");
    if stroke_none || has_zero_stroke_width(elem) {
        // Without a stroke to inherit nothing has to be said about it. Otherwise keep the one
        // attribute that turns it off.
        let off_switch = match (context.inherited.contains("stroke"), stroke_none) {
            (false, _) => None,
            (true, true) => Some("stroke"),
            (true, false) => Some("stroke-width"),
        };
        elem.attributes.retain(|name, _| {
            Some(name.as_str()) == off_switch
                || !matches!(
                    name.as_str(),
                    "stroke"
                        | "stroke-width"
                        | "stroke-opacity"
                        | "stroke-linecap"
                        | "stroke-linejoin"
                        | "stroke-miterlimit"
                        | "stroke-dasharray"
                        | "stroke-dashoffset"
                )
        });
    }

    if is_explicit_none(elem, "fill") {
        elem.attributes
            .retain(|name, _| !matches!(name.as_str(), "fill-opacity" | "fill-rule"));
    }
}

fn is_explicit_none(elem: &Element, attr: &str) -> bool {
    elem.attributes
        .get(attr)
        .is_some_and(|value| value == "none")
}

fn has_zero_stroke_width(elem: &Element) -> bool {
    elem.attributes
        .get("stroke-width")
        .is_some_and(|value| matches!(value.trim(), "0" | "0px" | "0.0" | "0.0px"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_invisible_rect() {
        let input = "<svg><rect fill=\"none\" stroke=\"none\"/></svg>";
        let expected = "<svg/>";
        let mut doc = parser::parse(input).unwrap();
        RemoveUselessStrokeAndFill.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_visible() {
        let input = "<svg><rect fill=\"none\" stroke=\"red\"/></svg>";
        // fill none kept because default is black
        let mut doc = parser::parse(input).unwrap();
        RemoveUselessStrokeAndFill.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_remove_zero_width_stroke() {
        let input = "<svg><rect stroke=\"red\" stroke-width=\"0\"/></svg>";
        let expected = "<svg><rect/></svg>"; // stroke removed, default fill (black) remains implied?
                                             // Wait, input has no fill, so default is black.
                                             // Result has no attributes, so default black. Correct.

        // If input was fill="none" stroke="red" width="0"
        // stroke removed -> invisible -> element removed?

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessStrokeAndFill.apply(&mut doc);
        // stroke and stroke-width removed.
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_useless_stroke_attributes_when_stroke_is_none() {
        let input = "<svg><path d=\"M0 0\" stroke=\"none\" stroke-width=\"4\" stroke-linecap=\"round\" stroke-opacity=\".5\" fill=\"red\"/></svg>";
        let expected = "<svg><path d=\"M0 0\" fill=\"red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessStrokeAndFill.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_useless_fill_attributes_when_fill_is_none() {
        let input =
            "<svg><path d=\"M0 0\" fill=\"none\" fill-rule=\"evenodd\" fill-opacity=\".5\" stroke=\"red\"/></svg>";
        let expected = "<svg><path d=\"M0 0\" fill=\"none\" stroke=\"red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUselessStrokeAndFill.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }
}
