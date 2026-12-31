use crate::plugins::Plugin;
use crate::tree::{Document, Node};

/// Removes `width` and `height` from the root `<svg>` when it has a `viewBox`. The image then fills
/// its container instead of having a size of its own, so this is off by default.
pub struct RemoveDimensions;

impl Plugin for RemoveDimensions {
    fn apply(&self, doc: &mut Document) {
        // Only the root: a nested <svg> is laid out by its width and height.
        for node in &mut doc.root {
            if let Node::Element(elem) = node {
                if elem.name == "svg" && elem.attributes.contains_key("viewBox") {
                    elem.attributes.shift_remove("width");
                    elem.attributes.shift_remove("height");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_dimensions() {
        let input = "<svg width=\"100\" height=\"100\" viewBox=\"0 0 100 100\"><rect/></svg>";
        let expected = "<svg viewBox=\"0 0 100 100\"><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveDimensions.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_dimensions_if_no_viewbox() {
        let input = "<svg width=\"100\" height=\"100\"><rect/></svg>";
        let mut doc = parser::parse(input).unwrap();
        RemoveDimensions.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }
}
