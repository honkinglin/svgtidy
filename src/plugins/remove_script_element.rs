use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct RemoveScriptElement;

impl Plugin for RemoveScriptElement {
    fn apply(&self, doc: &mut Document) {
        remove_script_recursive(&mut doc.root);
    }
}

fn remove_script_recursive(nodes: &mut Vec<Node>) {
    nodes.retain(|node| {
        if let Node::Element(elem) = node {
            // Also matches prefixed XHTML scripts inside <foreignObject>, e.g. <html:script>.
            // <foreignObject> itself is kept: its content is rendered.
            let local_name = elem.name.rsplit(':').next().unwrap_or(&elem.name);
            if local_name == "script" {
                return false;
            }
        }
        true
    });

    for node in nodes {
        if let Node::Element(elem) = node {
            elem.attributes
                .retain(|key, value| !is_script_attr(key, value));
            remove_script_recursive(&mut elem.children);
        }
    }
}

fn is_script_attr(key: &str, value: &str) -> bool {
    if key.to_ascii_lowercase().starts_with("on") {
        return true;
    }

    // The name of a namespace is not a link, and attributes with its prefix need it.
    if key.starts_with("xmlns") {
        return false;
    }

    let normalized = value.trim_start().to_ascii_lowercase();
    normalized.starts_with("javascript:")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_remove_script() {
        let input = "<svg><script>alert(1)</script><rect/></svg>";
        let expected = "<svg><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveScriptElement.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_script_attrs() {
        let input =
            "<svg><rect onclick=\"alert(1)\" href=\"javascript:alert(1)\" width=\"10\"/></svg>";
        let expected = "<svg><rect width=\"10\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveScriptElement.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_foreign_object_but_remove_its_scripts() {
        let input = "<svg><foreignObject><div onclick=\"x()\">hi<script>x()</script><html:script>y()</html:script></div></foreignObject><rect/></svg>";
        let expected = "<svg><foreignObject><div>hi</div></foreignObject><rect/></svg>";

        let mut doc = parser::parse(input).unwrap();
        RemoveScriptElement.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }
}
