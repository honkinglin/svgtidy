use crate::tree::{Document, Element, Node};

pub fn print(doc: &Document) -> String {
    let mut out = String::new();
    for node in &doc.root {
        print_node(node, &mut out);
    }
    out
}

pub fn print_pretty(doc: &Document) -> String {
    let mut out = String::new();
    for node in &doc.root {
        print_node_pretty(node, &mut out, 0);
    }
    out
}

fn print_node(node: &Node, out: &mut String) {
    match node {
        Node::Element(elem) => {
            print_start(elem, out);

            if elem.children.is_empty() {
                out.push_str("/>");
            } else {
                out.push('>');
                for child in &elem.children {
                    print_node(child, out);
                }
                out.push_str("</");
                out.push_str(&elem.name);
                out.push('>');
            }
        }
        Node::Text(text) => {
            out.push_str(text);
        }
        Node::Comment(text) => {
            out.push_str("<!--");
            out.push_str(text);
            out.push_str("-->");
        }
        Node::Cdata(text) => {
            out.push_str("<![CDATA[");
            out.push_str(text);
            out.push_str("]]>");
        }
        Node::ProcessingInstruction(target, content) => {
            out.push_str("<?");
            out.push_str(target);
            if let Some(c) = content {
                out.push(' ');
                out.push_str(c);
            }
            out.push_str("?>");
        }
        Node::Doctype(text) => {
            out.push_str("<!DOCTYPE ");
            out.push_str(text);
            out.push_str(">");
        }
    }
}

fn print_node_pretty(node: &Node, out: &mut String, indent: usize) {
    let elem = match node {
        Node::Element(elem) if !elem.children.is_empty() && !is_space_significant(elem) => elem,
        // Only the indentation of the source.
        Node::Text(text) if text.trim().is_empty() => return,
        _ => {
            write_indent(out, indent);
            print_node(node, out);
            out.push('\n');
            return;
        }
    };

    write_indent(out, indent);
    print_start(elem, out);
    out.push_str(">\n");
    for child in &elem.children {
        print_node_pretty(child, out, indent + 1);
    }
    write_indent(out, indent);
    out.push_str("</");
    out.push_str(&elem.name);
    out.push_str(">\n");
}

/// Writes a start tag up to the `>` or `/>`.
fn print_start(elem: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&elem.name);
    for (k, v) in &elem.attributes {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        push_attr_value(out, v);
        out.push('"');
    }
}

/// True if line breaks and indentation between the children would be part of the content.
fn is_space_significant(elem: &Element) -> bool {
    let name = elem.name.rsplit(':').next().unwrap_or_default();
    matches!(
        name,
        "text" | "foreignObject" | "title" | "desc" | "style" | "script"
    ) || elem.children.iter().any(|child| match child {
        Node::Text(text) => !text.trim().is_empty(),
        Node::Cdata(_) => true,
        _ => false,
    })
}

/// Writes an attribute value for a double-quoted attribute.
///
/// Values are kept as they appeared in the source (entity references included), so only the
/// characters that would break the markup are escaped: `"` can appear when the source used
/// single quotes or a plugin produced it (e.g. CSS `font-family:"Open Sans"`), and `<` can come
/// from CSS text moved out of a `<style>` element.
fn push_attr_value(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            _ => out.push(c),
        }
    }
}

fn write_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[test]
    fn test_print_escapes_quotes_in_attribute_values() {
        // Single-quoted source attribute containing double quotes.
        let mut doc =
            crate::parser::parse("<svg><text font-family='\"Open Sans\"'/></svg>").unwrap();
        // `<` cannot appear in source attribute values, but plugins can produce it.
        if let Node::Element(svg) = &mut doc.root[0] {
            if let Node::Element(text) = &mut svg.children[0] {
                text.attributes
                    .insert("data-x".to_string(), "a<b".to_string());
            }
        }

        let expected = "<svg><text font-family=\"&quot;Open Sans&quot;\" data-x=\"a&lt;b\"/></svg>";
        assert_eq!(print(&doc), expected);
        assert!(
            print_pretty(&doc).contains("font-family=\"&quot;Open Sans&quot;\" data-x=\"a&lt;b\"")
        );
    }

    #[test]
    fn test_print_pretty_nested_elements() {
        let input = "<svg><g><rect width=\"10\"/></g></svg>";
        let doc = parser::parse(input).unwrap();

        let expected = "<svg>\n  <g>\n    <rect width=\"10\"/>\n  </g>\n</svg>\n";
        assert_eq!(print_pretty(&doc), expected);
    }

    #[test]
    fn test_print_pretty_keeps_text_inline() {
        let input = "<svg><text>Hello</text></svg>";
        let doc = parser::parse(input).unwrap();

        let expected = "<svg>\n  <text>Hello</text>\n</svg>\n";
        assert_eq!(print_pretty(&doc), expected);
    }

    /// Issue #9.
    #[test]
    fn test_print_pretty_adds_no_space_to_content() {
        for content in [
            r#"<text>ab<tspan fill="red">cd</tspan>ef</text>"#,
            r#"<text xml:space="preserve"> ab<tspan>cd</tspan> </text>"#,
            r#"<text><tspan>a<tspan>b</tspan></tspan><tspan>c</tspan></text>"#,
            r#"<text><tspan>a</tspan> <tspan>b</tspan></text>"#,
            r#"<svg:text><svg:tspan>a</svg:tspan><svg:tspan>b</svg:tspan></svg:text>"#,
            r#"<foreignObject><p><b>a</b><i>b</i></p></foreignObject>"#,
            r#"<style><![CDATA[a>b{fill:red}]]></style>"#,
            r#"<a>b<rect/></a>"#,
        ] {
            let doc = parser::parse(&format!("<svg><g>{content}</g></svg>")).unwrap();
            let expected = format!("<svg>\n  <g>\n    {content}\n  </g>\n</svg>\n");
            assert_eq!(print_pretty(&doc), expected);
        }
    }
}
