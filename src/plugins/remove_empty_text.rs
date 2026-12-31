use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct RemoveEmptyText;

impl Plugin for RemoveEmptyText {
    fn apply(&self, doc: &mut Document) {
        // xml:space is "default", which allows removing whitespace, unless it says "preserve".
        remove_empty_text_from_nodes(&mut doc.root, false);
    }
}

fn remove_empty_text_from_nodes(nodes: &mut Vec<Node>, preserve: bool) {
    if !preserve {
        nodes.retain(|node| !matches!(node, Node::Text(text) if text.trim().is_empty()));
    }

    for node in nodes {
        if let Node::Element(elem) = node {
            // Whitespace between <tspan>s is a visible space, and foreignObject holds HTML.
            if matches!(elem.name.as_str(), "text" | "foreignObject") {
                continue;
            }
            let preserve = match elem.attributes.get("xml:space").map(String::as_str) {
                Some("preserve") => true,
                Some("default") => false,
                _ => preserve,
            };
            remove_empty_text_from_nodes(&mut elem.children, preserve);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_empty_text() {
        let input = "<svg>   <rect/>   </svg>";
        let expected = "<svg><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyText.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_preserve_space() {
        let input = "<svg xml:space=\"preserve\">   <rect/>   </svg>";
        // Should keep the whitespace
        let expected = "<svg xml:space=\"preserve\">   <rect/>   </svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyText.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }

    #[test]
    fn test_nested_preserve() {
        let input = "<svg>   <g xml:space=\"preserve\">  </g>   </svg>";
        // Outer whitespace gone, inner kept
        let expected = "<svg><g xml:space=\"preserve\">  </g></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveEmptyText.apply(&mut doc);
        let output = printer::print(&doc);

        assert_eq!(output, expected);
    }
}
