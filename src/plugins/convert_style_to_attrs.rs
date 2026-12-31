use crate::plugins::util::{has_element, parse_declarations};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct ConvertStyleToAttrs;

impl Plugin for ConvertStyleToAttrs {
    fn apply(&self, doc: &mut Document) {
        // Rules win over attributes, but not over `style`.
        if !has_element(&doc.root, "style") {
            process_style(&mut doc.root);
        }
    }
}

fn process_style(nodes: &mut Vec<Node>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if let Some(style_val) = elem.attributes.get("style").cloned() {
                if let Some(declarations) = parse_declarations(&style_val) {
                    let mut remaining = Vec::new();

                    for (key, value) in declarations {
                        if should_convert_property(&key, &value) {
                            elem.attributes.insert(key, value);
                        } else {
                            remaining.push((key, value));
                        }
                    }

                    if remaining.is_empty() {
                        elem.attributes.shift_remove("style");
                    } else {
                        elem.attributes
                            .insert("style".to_string(), format_style(&remaining));
                    }
                }
            }

            process_style(&mut elem.children);
        }
    }
}

fn should_convert_property(key: &str, value: &str) -> bool {
    if key.starts_with("--") || value.contains("!important") {
        return false;
    }

    matches!(
        key,
        "clip-path"
            | "clip-rule"
            | "color"
            | "display"
            | "fill"
            | "fill-opacity"
            | "fill-rule"
            | "filter"
            | "mask"
            | "opacity"
            | "stop-color"
            | "stop-opacity"
            | "stroke"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-opacity"
            | "stroke-width"
            | "visibility"
    )
}

fn format_style(declarations: &[(String, String)]) -> String {
    declarations
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_convert_style() {
        let input = "<svg><rect style=\"fill: red; stroke: blue\" width=\"10\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertStyleToAttrs.apply(&mut doc);
        let out = printer::print(&doc);

        assert_eq!(
            out,
            "<svg><rect width=\"10\" fill=\"red\" stroke=\"blue\"/></svg>"
        );
    }

    #[test]
    fn test_preserve_important_style() {
        let input = "<svg><rect style=\"fill: red !important; stroke: blue\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertStyleToAttrs.apply(&mut doc);

        assert_eq!(
            printer::print(&doc),
            "<svg><rect style=\"fill: red !important\" stroke=\"blue\"/></svg>"
        );
    }

    #[test]
    fn test_preserve_custom_property() {
        let input = "<svg><rect style=\"--brand: #fff; fill: red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertStyleToAttrs.apply(&mut doc);

        assert_eq!(
            printer::print(&doc),
            "<svg><rect style=\"--brand: #fff\" fill=\"red\"/></svg>"
        );
    }

    #[test]
    fn test_preserve_non_presentation_property() {
        let input = "<svg><rect style=\"transform: rotate(45deg); fill: red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertStyleToAttrs.apply(&mut doc);

        assert_eq!(
            printer::print(&doc),
            "<svg><rect style=\"transform: rotate(45deg)\" fill=\"red\"/></svg>"
        );
    }

    #[test]
    fn test_keep_style_when_parsing_is_unsafe() {
        let input = "<svg><rect style=\"fill: red; broken-decl\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertStyleToAttrs.apply(&mut doc);

        assert_eq!(printer::print(&doc), input);
    }
}
