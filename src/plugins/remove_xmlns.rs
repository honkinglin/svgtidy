use crate::plugins::Plugin;
use crate::tree::{Document, Node};

/// Removes `xmlns` from the root `<svg>`, which is not needed for SVG inside of HTML. A file
/// without it does not work as an image, so this is off by default.
pub struct RemoveXMLNS;

impl Plugin for RemoveXMLNS {
    fn apply(&self, doc: &mut Document) {
        for node in &mut doc.root {
            if let Node::Element(elem) = node {
                if elem.name == "svg" {
                    elem.attributes.shift_remove("xmlns");
                }
            }
        }
    }
}
