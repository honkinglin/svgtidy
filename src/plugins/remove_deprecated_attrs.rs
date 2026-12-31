use crate::plugins::util::stylesheet_selectors;
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

/// Removes attributes of the root `<svg>` that no renderer looks at.
pub struct RemoveDeprecatedAttrs;

impl Plugin for RemoveDeprecatedAttrs {
    fn apply(&self, doc: &mut Document) {
        if stylesheet_selectors(&doc.root).contains('[') {
            return;
        }
        for node in &mut doc.root {
            if let Node::Element(elem) = node {
                if elem.name == "svg" {
                    for name in ["version", "baseProfile", "zoomAndPan", "contentScriptType"] {
                        elem.attributes.shift_remove(name);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parser, printer};

    #[test]
    fn test_removes_version_from_the_root() {
        let run = |input: &str| {
            let mut doc = parser::parse(input).unwrap();
            RemoveDeprecatedAttrs.apply(&mut doc);
            printer::print(&doc)
        };
        assert_eq!(
            run(r#"<svg version="1.1" baseProfile="full" id="a"/>"#),
            r#"<svg id="a"/>"#
        );
        let styled = "<svg version=\"1.1\"><style>svg[version]{fill:red}</style></svg>";
        assert_eq!(run(styled), styled);
    }
}
