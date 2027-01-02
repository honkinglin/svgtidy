use crate::plugins::util::{
    animated_ids, is_animated, selectors_depend_on_names, style_may_set, stylesheet_may_set,
    stylesheet_selectors,
};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::collections::HashSet;

pub struct ConvertEllipseToCircle;

impl Plugin for ConvertEllipseToCircle {
    fn apply(&self, doc: &mut Document) {
        let names = ["ellipse", "circle"];
        if selectors_depend_on_names(&stylesheet_selectors(&doc.root), &names)
            || stylesheet_may_set(&doc.root, &["rx", "ry"])
        {
            return;
        }
        let animated = animated_ids(&doc.root);
        process_nodes(&mut doc.root, &animated);
    }
}

fn process_nodes(nodes: &mut Vec<Node>, animated: &HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            // An animation or CSS for rx or ry would have nothing to act on once it is a circle.
            if elem.name == "ellipse"
                && !is_animated(elem, animated)
                && !style_may_set(elem, &["rx", "ry"])
            {
                let rx = elem.attributes.get("rx").cloned();
                let ry = elem.attributes.get("ry").cloned();

                if let (Some(rx_val), Some(ry_val)) = (rx, ry) {
                    if rx_val == ry_val {
                        elem.name = "circle".to_string();
                        elem.attributes.shift_remove("rx");
                        elem.attributes.shift_remove("ry");
                        elem.attributes.insert("r".to_string(), rx_val);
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
    fn test_convert_ellipse() {
        let input = "<svg><ellipse cx=\"10\" cy=\"10\" rx=\"5\" ry=\"5\"/></svg>";
        let expected = "<svg><circle cx=\"10\" cy=\"10\" r=\"5\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertEllipseToCircle.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_ellipse() {
        let input = "<svg><ellipse rx=\"5\" ry=\"10\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        ConvertEllipseToCircle.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_animated_ellipse() {
        let input = "<svg><ellipse rx=\"2\" ry=\"2\"><animate attributeName=\"rx\" to=\"4\"/></ellipse></svg>";
        let mut doc = parser::parse(input).unwrap();
        ConvertEllipseToCircle.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }
}
