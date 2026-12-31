use crate::plugins::util::InheritedProperties;
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct RemoveUnknownsAndDefaults;

impl Default for RemoveUnknownsAndDefaults {
    fn default() -> Self {
        Self
    }
}

impl Plugin for RemoveUnknownsAndDefaults {
    fn apply(&self, doc: &mut Document) {
        let inherited = InheritedProperties::collect(&doc.root);
        process_nodes(&mut doc.root, &inherited);
    }
}

fn process_nodes(nodes: &mut Vec<Node>, inherited: &InheritedProperties) {
    for node in nodes {
        if let Node::Element(elem) = node {
            let elem_name = elem.name.clone();
            // A missing rx takes the value of ry and the other way round, so a zero can only be
            // dropped if the other one is not set to something else.
            let square_corners = ["rx", "ry"].iter().all(|attr| {
                elem.attributes
                    .get(*attr)
                    .is_none_or(|value| is_zero(value))
            });
            elem.attributes.retain(|key, value| {
                !should_remove_default(&elem_name, key, value, square_corners, inherited)
            });
            process_nodes(&mut elem.children, inherited);
        }
    }
}

fn should_remove_default(
    elem_name: &str,
    key: &str,
    value: &str,
    square_corners: bool,
    inherited: &InheritedProperties,
) -> bool {
    match key {
        // These are inherited, so they can only go if no element passes another value on.
        "stroke-width" => is_one(value) && !inherited.contains(key),
        "stroke-opacity" | "fill-opacity" => value == "1" && !inherited.contains(key),
        "letter-spacing" | "word-spacing" => value == "normal" && !inherited.contains(key),
        "stop-opacity" => value == "1",
        "dx" | "dy" => is_zero(value) && elem_name == "feOffset",

        // Shape-position defaults are only removed for element types where omission
        // is known to be equivalent. Keep the rules conservative.
        "x" | "y" => is_zero(value) && matches!(elem_name, "rect" | "image" | "use"),
        "cx" | "cy" => is_zero(value) && matches!(elem_name, "circle" | "ellipse"),
        "r" => is_zero(value) && elem_name == "circle",
        "rx" | "ry" => is_zero(value) && elem_name == "rect" && square_corners,

        _ => false,
    }
}

fn is_zero(value: &str) -> bool {
    matches!(value, "0" | "0px" | "0pt" | "0em")
}

fn is_one(value: &str) -> bool {
    matches!(value, "1" | "1px")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_defaults() {
        let input = "<svg><rect x=\"0\" y=\"0\" width=\"100\" stroke-width=\"1\"/></svg>";
        let expected = "<svg><rect width=\"100\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUnknownsAndDefaults.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_preserve_custom_scale_attr() {
        let input = "<svg><g scale=\"1\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUnknownsAndDefaults.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_preserve_custom_rotate_attr() {
        let input = "<svg><g rotate=\"0\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUnknownsAndDefaults.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_preserve_zero_x_on_unlisted_element() {
        let input = "<svg><filter><feOffset x=\"0\"/></filter></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUnknownsAndDefaults.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_remove_zero_dx_on_fe_offset() {
        let input = "<svg><filter><feOffset dx=\"0\" dy=\"2\"/></filter></svg>";
        let expected = "<svg><filter><feOffset dy=\"2\"/></filter></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveUnknownsAndDefaults.apply(&mut doc);

        assert_eq!(printer::print(&doc), expected);
    }
}
