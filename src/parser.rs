use crate::tree::{Document, Element, Node};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use xmlparser::{EntityDefinition, Token, Tokenizer};

/// Upper bound on the size of any single expanded entity, and on all expansion in a document.
/// Guards against "billion laughs" style entity bombs.
const MAX_ENTITY_LEN: usize = 1 << 20;
const MAX_TOTAL_EXPANSION: usize = 16 << 20;

/// Entities declared in the document's internal DTD subset.
///
/// References to them are expanded while parsing, because the DOCTYPE that declares them is
/// usually removed (removeDoctype), which would leave references nothing could resolve.
#[derive(Default)]
struct Entities {
    values: HashMap<String, String>,
    external: HashSet<String>,
    expanded: usize,
}

impl Entities {
    fn expand<'a>(&mut self, input: &'a str) -> Result<Cow<'a, str>, String> {
        if (self.values.is_empty() && self.external.is_empty()) || !input.contains('&') {
            return Ok(Cow::Borrowed(input));
        }

        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(start) = rest.find('&') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find(';') else {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            };
            let name = &after[..end];
            if let Some(value) = self.values.get(name) {
                self.expanded += value.len();
                if self.expanded > MAX_TOTAL_EXPANSION {
                    return Err("Entity expansion is too large".to_string());
                }
                out.push_str(value);
            } else if self.external.contains(name) {
                return Err(format!("External entity &{}; is not supported", name));
            } else {
                // Predefined (&amp;), character (&#169;) or unknown references stay as written.
                out.push('&');
                out.push_str(name);
                out.push(';');
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(Cow::Owned(out))
    }

    fn declare(&mut self, name: &str, definition: EntityDefinition) -> Result<(), String> {
        match definition {
            EntityDefinition::EntityValue(value) => {
                // Values may refer to entities declared earlier.
                let value = self.expand(value.as_str())?.into_owned();
                if value.len() > MAX_ENTITY_LEN {
                    return Err(format!("Entity &{}; is too large", name));
                }
                self.values.insert(name.to_string(), value);
            }
            EntityDefinition::ExternalId(_) => {
                self.external.insert(name.to_string());
            }
        }
        Ok(())
    }
}

pub fn parse(text: &str) -> Result<Document, String> {
    let mut doc = Document::new();
    let mut element_stack: Vec<Element> = Vec::new();
    let mut dtd_start: Option<usize> = None;
    let mut entities = Entities::default();

    for token in Tokenizer::from(text) {
        let token = token.map_err(|e| e.to_string())?;
        match token {
            Token::ElementStart { prefix, local, .. } => {
                let name = if prefix.is_empty() {
                    local.as_str().to_string()
                } else {
                    format!("{}:{}", prefix.as_str(), local.as_str())
                };
                let element = Element::new(name);
                element_stack.push(element);
            }
            Token::Attribute {
                prefix,
                local,
                value,
                ..
            } => {
                if let Some(current) = element_stack.last_mut() {
                    let key = if prefix.is_empty() {
                        local.as_str().to_string()
                    } else {
                        format!("{}:{}", prefix.as_str(), local.as_str())
                    };
                    let value = entities.expand(value.as_str())?.into_owned();
                    current.attributes.insert(key, value);
                }
            }
            Token::ElementEnd { end, .. } => {
                match end {
                    xmlparser::ElementEnd::Open => {
                        // Just finished attributes, nothing to do
                    }
                    xmlparser::ElementEnd::Close(prefix, local) => {
                        let name = if prefix.is_empty() {
                            local.as_str().to_string()
                        } else {
                            format!("{}:{}", prefix.as_str(), local.as_str())
                        };
                        match element_stack.last() {
                            Some(open) if open.name == name => {}
                            Some(open) => {
                                return Err(format!(
                                    "Mismatched closing tag: expected </{}>, found </{}>",
                                    open.name, name
                                ));
                            }
                            None => return Err(format!("Unexpected closing tag </{}>", name)),
                        }
                        close_element(&mut doc, &mut element_stack);
                    }
                    xmlparser::ElementEnd::Empty => {
                        close_element(&mut doc, &mut element_stack);
                    }
                }
            }
            Token::Text { text } => {
                let content = entities.expand(text.as_str())?.into_owned();
                // Simple whitespace heuristic: if just whitespace, maybe ignore?
                // For now, keep everything to be safe.
                if let Some(current) = element_stack.last_mut() {
                    current.children.push(Node::Text(content));
                } else {
                    // Top level text? usually whitespace
                    // doc.root.push(Node::Text(content));
                }
            }
            Token::Comment { text, .. } => {
                let content = text.as_str().to_string();
                push_node(&mut doc, &mut element_stack, Node::Comment(content));
            }
            Token::Cdata { text, .. } => {
                push_node(
                    &mut doc,
                    &mut element_stack,
                    Node::Cdata(text.as_str().to_string()),
                );
            }
            Token::Declaration { span, .. } => {
                let raw = span.as_str();
                let content = raw
                    .strip_prefix("<?xml")
                    .and_then(|value| value.strip_suffix("?>"))
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string);
                push_node(
                    &mut doc,
                    &mut element_stack,
                    Node::ProcessingInstruction("xml".to_string(), content),
                );
            }
            Token::ProcessingInstruction {
                target, content, ..
            } => {
                let t = target.as_str().to_string();
                let c = content.map(|s| s.as_str().to_string());
                push_node(
                    &mut doc,
                    &mut element_stack,
                    Node::ProcessingInstruction(t, c),
                );
            }
            Token::DtdStart { span, .. } => {
                dtd_start = Some(span.start());
            }
            Token::DtdEnd { span } => {
                if let Some(start) = dtd_start.take() {
                    let raw = &text[start..span.end()];
                    if let Some(content) = doctype_content(raw) {
                        push_node(&mut doc, &mut element_stack, Node::Doctype(content));
                    }
                }
            }
            Token::EmptyDtd { span, .. } => {
                if let Some(content) = doctype_content(span.as_str()) {
                    push_node(&mut doc, &mut element_stack, Node::Doctype(content));
                }
            }
            Token::EntityDeclaration {
                name, definition, ..
            } => {
                entities.declare(name.as_str(), definition)?;
            }
        }
    }

    if let Some(open) = element_stack.last() {
        return Err(format!("Unclosed element <{}>", open.name));
    }

    Ok(doc)
}

fn close_element(doc: &mut Document, element_stack: &mut Vec<Element>) {
    if let Some(element) = element_stack.pop() {
        if let Some(parent) = element_stack.last_mut() {
            parent.children.push(Node::Element(element));
        } else {
            doc.root.push(Node::Element(element));
        }
    }
}

fn push_node(doc: &mut Document, element_stack: &mut [Element], node: Node) {
    if let Some(current) = element_stack.last_mut() {
        current.children.push(node);
    } else {
        doc.root.push(node);
    }
}

fn doctype_content(raw: &str) -> Option<String> {
    raw.strip_prefix("<!DOCTYPE")
        .and_then(|value| value.strip_suffix('>'))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printer;

    #[test]
    fn test_parse_preserves_xml_declaration() {
        let input = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg></svg>";
        let doc = parse(input).unwrap();

        assert_eq!(
            printer::print(&doc),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg/>"
        );
    }

    #[test]
    fn test_parse_preserves_doctype() {
        let input =
            "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg></svg>";
        let doc = parse(input).unwrap();

        assert_eq!(
            printer::print(&doc),
            "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg/>"
        );
    }

    #[test]
    fn test_parse_expands_internal_entities() {
        let input = "<!DOCTYPE svg [ <!ENTITY red \"#f00\"> <!ENTITY label \"a &amp; &red;\"> ]><svg fill=\"&red;\"><text>&label; &amp; &#169;</text></svg>";
        let doc = parse(input).unwrap();
        let printed = printer::print(&doc);

        assert!(
            printed.ends_with("<svg fill=\"#f00\"><text>a &amp; #f00 &amp; &#169;</text></svg>")
        );
    }

    #[test]
    fn test_parse_rejects_entity_bombs() {
        let mut input = String::from("<!DOCTYPE svg [ <!ENTITY a0 \"xxxxxxxxxx\">");
        for i in 1..10 {
            let refs = format!("&a{};", i - 1).repeat(10);
            input.push_str(&format!(" <!ENTITY a{} \"{}\">", i, refs));
        }
        input.push_str(" ]><svg><text>&a9;</text></svg>");

        assert!(parse(&input).is_err());
    }

    #[test]
    fn test_parse_rejects_external_entity_references() {
        let input = "<!DOCTYPE svg [ <!ENTITY ext SYSTEM \"file:///etc/passwd\"> ]><svg><text>&ext;</text></svg>";
        assert!(parse(input).is_err());
    }

    #[test]
    fn test_parse_rejects_unclosed_element() {
        assert!(parse("<svg><g>").is_err());
    }

    #[test]
    fn test_parse_rejects_mismatched_closing_tag() {
        assert!(parse("<svg><g></svg>").is_err());
        assert!(parse("<svg></svg></g>").is_err());
    }
}
