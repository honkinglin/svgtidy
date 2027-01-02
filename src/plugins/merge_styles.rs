use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};

pub struct MergeStyles;

impl Plugin for MergeStyles {
    fn apply(&self, doc: &mut Document) {
        process_nodes(&mut doc.root);
    }
}

fn process_nodes(nodes: &mut Vec<Node>) {
    for node in nodes.iter_mut() {
        if let Node::Element(elem) = node {
            process_nodes(&mut elem.children);
        }
    }

    merge_style_siblings(nodes);
}

fn merge_style_siblings(nodes: &mut Vec<Node>) {
    let mut merged = Vec::with_capacity(nodes.len());

    for node in nodes.drain(..) {
        match node {
            Node::Element(elem) if elem.local_name() == "style" => {
                if let Some(Node::Element(previous)) = merged.last_mut() {
                    if previous.name == elem.name
                        && previous.attributes == elem.attributes
                        && can_merge_style_element(previous)
                        && can_merge_style_element(&elem)
                        && (is_cdata(previous) == is_cdata(&elem)
                            || escapes_len(previous) + escapes_len(&elem) <= SAVED)
                    {
                        append_style_contents(previous, &elem);
                        continue;
                    }
                }

                merged.push(Node::Element(elem));
            }
            other => merged.push(other),
        }
    }

    *nodes = merged;
}

/// The length of `<![CDATA[]]>` and `</style><style>`, which are gone after merging.
const SAVED: usize = 27;

/// How much longer CSS from CDATA gets as text.
fn escapes_len(elem: &Element) -> usize {
    let len = |child: &Node| match child {
        Node::Cdata(css) => 4 * css.matches('&').count() + 3 * css.matches('<').count(),
        _ => 0,
    };
    elem.children.iter().map(len).sum()
}

/// True if the CSS has to stay in CDATA: outside of it, every `&` and `<` would need an escape.
fn is_cdata(elem: &Element) -> bool {
    elem.children
        .iter()
        .any(|child| matches!(child, Node::Cdata(css) if css.contains(['&', '<'])))
}

fn can_merge_style_element(elem: &Element) -> bool {
    let is_text = |child: &Node| matches!(child, Node::Text(_));
    let is_any = |child: &Node| matches!(child, Node::Text(_) | Node::Cdata(_));
    elem.children.iter().all(is_any)
        // `&lt;` in text and `<` in CDATA can't be joined.
        && !(is_cdata(elem) && elem.children.iter().any(is_text))
        && is_self_contained(&collect_style_text(&elem.children, true))
}

/// False if the CSS would mean something else, or change what follows, with other CSS around it.
fn is_self_contained(css: &str) -> bool {
    // These only work at the start of a stylesheet.
    if ["@import", "@charset", "@namespace"]
        .iter()
        .any(|rule| css.contains(rule))
    {
        return false;
    }

    // An error in one stylesheet must not swallow rules of the next one.
    let count = |c: char| css.matches(c).count();
    count('{') == count('}')
        && count('(') == count(')')
        && count('"') % 2 == 0
        && count('\'') % 2 == 0
        && css.matches("/*").count() == css.matches("*/").count()
}

fn append_style_contents(target: &mut Element, source: &Element) {
    let in_cdata = is_cdata(target) && is_cdata(source);
    let target_text = collect_style_text(&target.children, in_cdata);
    let source_text = collect_style_text(&source.children, in_cdata);

    let joined = match (target_text.is_empty(), source_text.is_empty()) {
        (true, true) => String::new(),
        (true, false) => source_text,
        (false, true) => target_text,
        (false, false) => format!("{target_text}\n{source_text}"),
    };

    target.children.clear();
    if !joined.is_empty() {
        target.children.push(if in_cdata {
            Node::Cdata(joined)
        } else {
            Node::Text(joined)
        });
    }
}

fn collect_style_text(children: &[Node], in_cdata: bool) -> String {
    let mut out = String::new();

    for child in children {
        match child {
            Node::Cdata(text) if !in_cdata => {
                out.push_str(&text.replace('&', "&amp;").replace('<', "&lt;"))
            }
            Node::Text(text) | Node::Cdata(text) => out.push_str(text),
            _ => {}
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_merge_adjacent_styles() {
        let input = "<svg><style>.a{fill:red}</style><style>.b{fill:blue}</style><rect/></svg>";
        let expected = "<svg><style>.a{fill:red}\n.b{fill:blue}</style><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        MergeStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_do_not_merge_styles_with_different_attributes() {
        let input =
            "<svg><style media=\"screen\">.a{fill:red}</style><style>.b{fill:blue}</style></svg>";

        let mut doc = parser::parse(input).unwrap();
        MergeStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_merge_nested_styles_per_parent() {
        let input = "<svg><defs><style>.a{fill:red}</style><style>.b{fill:blue}</style></defs><style>.c{fill:green}</style></svg>";
        let expected =
            "<svg><defs><style>.a{fill:red}\n.b{fill:blue}</style></defs><style>.c{fill:green}</style></svg>";

        let mut doc = parser::parse(input).unwrap();
        MergeStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_do_not_merge_non_adjacent_styles() {
        let input = "<svg><style>.a{fill:red}</style><rect/><style>.b{fill:blue}</style></svg>";

        let mut doc = parser::parse(input).unwrap();
        MergeStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }
}
