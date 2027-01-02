use crate::path::{parse_path_data, sampled_outline};
use crate::plugins::paint::Paint;
use crate::plugins::util::{animated_ids, is_animated, may_have_url, NumberLexer};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::collections::HashSet;

/// Removes paths outside of the `viewBox`. They show up if the image is stretched to another
/// aspect ratio or with `overflow="visible"`, so this is off by default.
pub struct RemoveOffCanvasPaths;

impl Plugin for RemoveOffCanvasPaths {
    fn apply(&self, doc: &mut Document) {
        let paint = Paint::root(&doc.root);
        if paint.is_unpredictable() {
            return;
        }
        let animated = animated_ids(&doc.root);
        for node in &mut doc.root {
            let Node::Element(svg) = node else { continue };
            let Some(view_box) = svg.attributes.get("viewBox") else {
                continue;
            };
            let mut lexer = NumberLexer::new(view_box);
            let numbers: Vec<f64> = std::iter::from_fn(|| lexer.read_number()).collect();
            let [x, y, width, height] = numbers[..] else {
                continue;
            };
            let context = Context {
                canvas: [x, y, x + width, y + height],
                animated: &animated,
            };
            let paint = paint.enter(svg);
            remove_in(&mut svg.children, &context, &paint);
        }
    }
}

struct Context<'a> {
    /// Left, top, right, bottom.
    canvas: [f64; 4],
    animated: &'a HashSet<String>,
}

fn remove_in(nodes: &mut Vec<Node>, context: &Context, parent: &Paint) {
    nodes.retain_mut(|node| {
        let Node::Element(elem) = node else {
            return true;
        };
        // Moved, or used somewhere else, or part of the area an effect applies to.
        let is_fixed = elem.attributes.iter().all(|(name, value)| {
            !matches!(name.as_str(), "id" | "transform" | "style")
                && (!may_have_url(value) || matches!(name.as_str(), "fill" | "stroke"))
        }) && !is_animated(elem, context.animated);
        if !is_fixed {
            return true;
        }
        let paint = parent.enter(elem);
        match elem.name.as_str() {
            "g" => {
                remove_in(&mut elem.children, context, &paint);
                true
            }
            "path" => !is_outside(elem.attributes.get("d"), context, &paint),
            _ => true,
        }
    });
}

fn is_outside(d: Option<&String>, context: &Context, paint: &Paint) -> bool {
    let Some(commands) = d.and_then(|d| parse_path_data(d)) else {
        return false;
    };
    if paint.may_have_markers() {
        return false;
    }
    let mut margin = 0.0;
    if paint.may_have_stroke() {
        let width = paint.number("stroke-width", 1.0);
        let miter = paint.number("stroke-miterlimit", 4.0);
        let (Some(width), Some(miter)) = (width, miter) else {
            return false;
        };
        margin = width * miter.max(1.5) / 2.0;
    }
    let points: Vec<(f64, f64)> = sampled_outline(&commands).into_iter().flatten().collect();
    let [left, top, right, bottom] = context.canvas;
    !points.is_empty()
        && (points.iter().all(|(x, _)| *x < left - margin)
            || points.iter().all(|(x, _)| *x > right + margin)
            || points.iter().all(|(_, y)| *y < top - margin)
            || points.iter().all(|(_, y)| *y > bottom + margin))
}
