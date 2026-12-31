use crate::plugins::util::stylesheet_selectors;
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

/// Replaces `xlink:href` with `href`. Programs without support for SVG 2 only know `xlink:href`, so
/// this is off by default.
pub struct RemoveXlink;

impl Plugin for RemoveXlink {
    fn apply(&self, doc: &mut Document) {
        // `a[xlink|href]`
        if !stylesheet_selectors(&doc.root).contains('[') {
            process_nodes(&mut doc.root);
        }
    }
}

fn process_nodes(nodes: &mut [Node]) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if let Some(index) = elem.attributes.get_index_of("xlink:href") {
                if let Some((_, value)) = elem.attributes.shift_remove_index(index) {
                    // `href` wins if there are both.
                    if !elem.attributes.contains_key("href") {
                        elem.attributes
                            .shift_insert(index, "href".to_string(), value);
                    }
                }
            }
            if let Some(show) = elem.attributes.shift_remove("xlink:show") {
                if show.trim() == "new" && !elem.attributes.contains_key("target") {
                    elem.attributes
                        .insert("target".to_string(), "_blank".to_string());
                }
            }
            // These have no effect in browsers.
            for name in ["type", "role", "arcrole", "actuate"] {
                elem.attributes.shift_remove(&format!("xlink:{name}"));
            }
            if let Some(name) = elem.attributes.get_mut("attributeName") {
                if name.trim() == "xlink:href" {
                    *name = "href".to_string();
                }
            }
            process_nodes(&mut elem.children);
        }
    }
}
