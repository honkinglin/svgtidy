use crate::plugins::util::{extra_decimals, Scales};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct CleanupListOfValues {
    pub float_precision: usize,
    pub leading_zero: bool,
    pub default_px: bool,
    pub convert_to_px: bool,
    // Target lists: viewBox, points, dx, dy, x, y, rotate (list), enable-background
}

impl Default for CleanupListOfValues {
    fn default() -> Self {
        Self {
            float_precision: 3,
            leading_zero: true,
            default_px: true,
            convert_to_px: true,
        }
    }
}

impl Plugin for CleanupListOfValues {
    fn apply(&self, doc: &mut Document) {
        let scales = Scales::collect(&doc.root);
        process_lists(&mut doc.root, self, &scales, 1.0);
    }
}

fn process_lists(nodes: &mut Vec<Node>, opts: &CleanupListOfValues, scales: &Scales, parent: f64) {
    let list_attrs = ["viewBox", "points", "dx", "dy", "x", "y", "rotate"];

    for node in nodes {
        if let Node::Element(elem) = node {
            let scale = scales.of(elem, parent);
            for attr in list_attrs {
                if let Some(val) = elem.attributes.get_mut(attr) {
                    let clean = cleanup_list(val, opts, extra_decimals(scale));
                    *val = clean;
                }
            }
            process_lists(&mut elem.children, opts, scales, scale);
        }
    }
}

fn cleanup_list(val: &str, opts: &CleanupListOfValues, extra: usize) -> String {
    // Split by comma or space
    // SVG lists can use both. "10, 20" or "10 20"
    // Normalize to spaces? Or commas? SVGO prefers spaces usually (fewer chars than ", ").

    let mut clean_str = String::new();
    let parts = val.replace(',', " ");

    for part in parts.split_whitespace() {
        if !clean_str.is_empty() {
            clean_str.push(' ');
        }

        if let Ok(num) = part.trim_end_matches("px").parse::<f64>() {
            clean_str.push_str(&crate::plugins::util::format_number(
                num,
                opts.float_precision + extra,
                opts.leading_zero,
            ));
        } else {
            clean_str.push_str(part);
        }
    }

    clean_str
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cleanup_viewbox() {
        let opts = CleanupListOfValues::default();
        let val = "0 0 100.500 100.1234";
        let out = cleanup_list(val, &opts, 0);
        assert_eq!(out, "0 0 100.5 100.123");
    }

    #[test]
    fn test_cleanup_points() {
        let opts = CleanupListOfValues::default();
        let val = "0,0 100,0 100,100"; // commans
        let out = cleanup_list(val, &opts, 0);
        assert_eq!(out, "0 0 100 0 100 100");
    }
}
