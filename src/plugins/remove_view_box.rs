use crate::plugins::util::NumberLexer;
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

/// Removes a `viewBox` that starts at 0 0 and is as large as `width` and `height`. The image looks
/// the same, but can't be resized with CSS anymore, so this is off by default.
pub struct RemoveViewBox;

impl Plugin for RemoveViewBox {
    fn apply(&self, doc: &mut Document) {
        for node in &mut doc.root {
            let Node::Element(elem) = node else { continue };
            let size = |name: &str| -> Option<f64> {
                let value = elem.attributes.get(name)?.trim();
                value.trim_end_matches("px").parse().ok()
            };
            let (Some(width), Some(height)) = (size("width"), size("height")) else {
                continue;
            };
            let Some(view_box) = elem.attributes.get("viewBox") else {
                continue;
            };
            let mut lexer = NumberLexer::new(view_box);
            let numbers: Vec<f64> = std::iter::from_fn(|| lexer.read_number()).collect();
            if elem.name == "svg" && numbers == [0.0, 0.0, width, height] {
                elem.attributes.shift_remove("viewBox");
            }
        }
    }
}
