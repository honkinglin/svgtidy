//! Helpers shared by several plugins.

use crate::tree::{Element, Node};
use std::collections::HashSet;

/// Beyond this many decimal places an `f64` carries no more information, so rounding is skipped.
const MAX_PRECISION: usize = 15;

/// Rounds `n` to `precision` decimal places. Never panics, whatever the precision.
pub fn round_to(n: f64, precision: usize) -> f64 {
    if precision > MAX_PRECISION || !n.is_finite() {
        return n;
    }
    let factor = 10f64.powi(precision as i32);
    let rounded = (n * factor).round() / factor;
    if rounded.is_finite() {
        rounded
    } else {
        n
    }
}

/// Formats a number for SVG output: rounds to `precision`, prints `-0` as `0`, and drops
/// the leading zero of fractions (`0.5` → `.5`) when `strip_leading_zero` is set.
pub fn format_number(n: f64, precision: usize, strip_leading_zero: bool) -> String {
    // `+ 0.0` turns negative zero into positive zero.
    let s = (round_to(n, precision) + 0.0).to_string();
    if strip_leading_zero {
        if let Some(rest) = s.strip_prefix("0.") {
            return format!(".{}", rest);
        }
        if let Some(rest) = s.strip_prefix("-0.") {
            return format!("-.{}", rest);
        }
    }
    s
}

/// Animation elements, which change attributes of their parent or of the element they `href`.
pub fn is_animation_element(name: &str) -> bool {
    matches!(
        name,
        "animate" | "animateColor" | "animateMotion" | "animateTransform" | "set"
    )
}

/// True if the element has an animation element as a direct child.
pub fn has_animation_child(elem: &Element) -> bool {
    elem.children
        .iter()
        .any(|child| matches!(child, Node::Element(c) if is_animation_element(&c.name)))
}

/// Ids of elements that some animation element targets through `href` / `xlink:href`.
pub fn animated_ids(nodes: &[Node]) -> HashSet<String> {
    let mut ids = HashSet::new();
    collect_animated_ids(nodes, &mut ids);
    ids
}

fn collect_animated_ids(nodes: &[Node], ids: &mut HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if is_animation_element(&elem.name) {
                for attr in ["href", "xlink:href"] {
                    if let Some(id) = elem.attributes.get(attr).and_then(|v| v.strip_prefix('#')) {
                        ids.insert(id.to_string());
                    }
                }
            }
            collect_animated_ids(&elem.children, ids);
        }
    }
}

/// True if the element is animated, either by a child animation element or by one that
/// targets its id.
pub fn is_animated(elem: &Element, animated_ids: &HashSet<String>) -> bool {
    has_animation_child(elem)
        || elem
            .attributes
            .get("id")
            .is_some_and(|id| animated_ids.contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_number() {
        assert_eq!(format_number(0.5, 3, true), ".5");
        assert_eq!(format_number(-0.5, 3, true), "-.5");
        assert_eq!(format_number(0.5, 3, false), "0.5");
        assert_eq!(format_number(1.23456, 3, true), "1.235");
        assert_eq!(format_number(-0.0001, 3, true), "0");
        assert_eq!(format_number(-0.0, 3, true), "0");
    }

    #[test]
    fn test_high_precision_does_not_panic() {
        assert_eq!(format_number(1.123456789, 10, true), "1.123456789");
        assert_eq!(format_number(1.5, 255, true), "1.5");
        assert_eq!(round_to(1e300, 12), 1e300);
    }
}
