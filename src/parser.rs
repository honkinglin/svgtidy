use crate::tree::{Document, Element, Node};
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// Upper bound on the size of any single expanded entity, and on all expansion in a document.
/// Guards against "billion laughs" style entity bombs.
const MAX_ENTITY_LEN: usize = 1 << 20;
const MAX_TOTAL_EXPANSION: usize = 16 << 20;
/// How deep entities with elements can refer to each other. Guards against endless recursion.
const MAX_ENTITY_DEPTH: usize = 16;

/// Entities declared in the document's internal DTD subset.
///
/// References to them are expanded while parsing, because the DOCTYPE that declares them is
/// usually removed (removeDoctype), which would leave references nothing could resolve.
#[derive(Default)]
struct Entities {
    values: HashMap<String, String>,
    external: HashSet<String>,
    expanded: usize,
    /// The XML declaration names another encoding than UTF-8.
    is_ascii: bool,
}

impl Entities {
    /// Replaces references such as `&#35;` by the character, so that ids and CSS can be compared.
    /// Only for letters, digits and punctuation without a meaning in XML.
    fn decode_characters(&self, text: String) -> String {
        if !text.contains("&#") {
            return text;
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(start) = rest.find("&#") {
            out.push_str(&rest[..start]);
            rest = &rest[start..];
            let end = rest.find(';').map_or(rest.len(), |end| end + 1);
            let number = rest[2..end].trim_end_matches(';');
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => number.parse().ok(),
            }
            .filter(|_| !number.contains('+'));
            let character = code.and_then(char::from_u32).filter(|c| {
                if c.is_ascii() {
                    c.is_ascii_graphic() && !matches!(c, '&' | '<' | '>' | '"' | '\'')
                } else {
                    c.is_alphanumeric() && !self.is_ascii
                }
            });
            match character {
                Some(c) if rest[..end].ends_with(';') => out.push(c),
                _ => out.push_str(&rest[..end]),
            }
            rest = &rest[end..];
        }
        out + rest
    }

    /// For attributes, which can't contain elements.
    fn expand_attribute<'a>(&mut self, input: &'a str) -> Result<Cow<'a, str>, String> {
        let expanded = self.expand(input)?;
        if matches!(&expanded, Cow::Owned(value) if value.contains('<')) {
            return Err("An entity with elements can't be used in an attribute".to_string());
        }
        Ok(expanded)
    }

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
                // Elements take far more memory than text.
                let weight = if value.contains('<') { 16 } else { 1 };
                self.expanded += value.len() * weight;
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

    fn declare(&mut self, declaration: EntityDeclaration) -> Result<(), String> {
        // The first declaration of an entity is the binding one.
        let name = declaration.name;
        if self.values.contains_key(name) || self.external.contains(name) {
            return Ok(());
        }
        let Some(value) = declaration.value else {
            self.external.insert(name.to_string());
            return Ok(());
        };

        // Values may refer to entities declared earlier.
        let value = self.expand(value)?.into_owned();
        if value.len() > MAX_ENTITY_LEN {
            return Err(format!("Entity &{}; is too large", name));
        }
        self.values.insert(name.to_string(), value);
        Ok(())
    }
}

struct EntityDeclaration<'a> {
    name: &'a str,
    /// None if the value is in another file.
    value: Option<&'a str>,
}

/// The general entities that a DOCTYPE declares in its internal subset (`[...]`).
fn entity_declarations(doctype: &str) -> Vec<EntityDeclaration<'_>> {
    let mut declarations = Vec::new();
    let mut rest = doctype;

    // Quoted ids in front of the subset may contain anything.
    while let Some(start) = rest.find(['[', '"', '\'']) {
        let quote = &rest[start..start + 1];
        rest = &rest[start + 1..];
        if quote == "[" {
            break;
        }
        rest = rest.split_once(quote).map_or("", |(_, after)| after);
    }

    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
        } else if let Some(instruction) = rest.strip_prefix("<?") {
            rest = instruction.split_once("?>").map_or("", |(_, after)| after);
        } else {
            let end = declaration_end(rest);
            if let Some(entity) = rest[..end].strip_prefix("<!ENTITY") {
                declarations.extend(entity_declaration(entity));
            }
            rest = &rest[end..];
        }
    }
    declarations
}

/// Where the `>` is that closes a declaration; one in quotes does not.
fn declaration_end(declaration: &str) -> usize {
    let mut quote = None;
    for (idx, ch) in declaration.char_indices() {
        match (quote, ch) {
            (None, '>') => return idx,
            (None, '"' | '\'') => quote = Some(ch),
            (Some(open), _) if open == ch => quote = None,
            _ => {}
        }
    }
    declaration.len()
}

/// Parses ` name "value"` or ` name SYSTEM "file"`. Returns None for parameter entities (`% name`),
/// which can only be used inside the DOCTYPE.
fn entity_declaration(declaration: &str) -> Option<EntityDeclaration<'_>> {
    let (name, definition) = declaration.trim_start().split_once(char::is_whitespace)?;
    if name == "%" {
        return None;
    }
    let definition = definition.trim();
    let value = ['"', '\''].iter().find_map(|&quote| {
        definition
            .strip_prefix(quote)
            .and_then(|value| value.strip_suffix(quote))
    });
    Some(EntityDeclaration { name, value })
}

pub fn parse(text: &str) -> Result<Document, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entities = Entities::default();
    let mut element_stack: Vec<Element> = Vec::new();
    let (doc, has_root) = parse_nodes(text, &mut entities, &mut element_stack, 0)?;
    if let Some(open) = element_stack.last() {
        return Err(format!("Unclosed element <{}>", open.name));
    }
    if !has_root {
        return Err("There is no root element".to_string());
    }
    Ok(doc)
}

/// Parses text whose entities had elements in them, and which are now in their place.
fn parse_expanded(text: &str, entities: &mut Entities, depth: usize) -> Result<Vec<Node>, String> {
    if depth > MAX_ENTITY_DEPTH {
        return Err("The entities are nested too deeply".to_string());
    }
    // As if there were an element around it.
    let mut element_stack = vec![Element::new(String::new())];
    parse_nodes(text, entities, &mut element_stack, depth)
        .map_err(|error| format!("{error} in an entity"))?;
    match (element_stack.pop(), element_stack.is_empty()) {
        (Some(parent), true) => Ok(parent.children),
        _ => Err("Unclosed element in an entity".to_string()),
    }
}

/// Adds nodes to the last element of the stack, or to the document if the stack is empty.
/// `depth` counts the entities around the text. Also returns whether there was a root element.
fn parse_nodes(
    text: &str,
    entities: &mut Entities,
    element_stack: &mut Vec<Element>,
    depth: usize,
) -> Result<(Document, bool), String> {
    let mut reader = Reader::from_str(text);
    // A stray `&` is common in hand-written files, and is written back as it is.
    reader.config_mut().allow_dangling_amp = true;

    let mut doc = Document::new();
    let mut has_root = false;
    let mut end = 0;

    // Text arrives in pieces, split at references.
    let mut pending_text = 0..0;

    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("{error} at {}", position(text, reader.error_position())))?;
        // The tree keeps text and attribute values as they are written in the file.
        let start = end;
        end = reader.buffer_position() as usize;
        let raw = &text[start..end];

        if matches!(event, Event::Text(_) | Event::GeneralRef(_)) {
            if pending_text.is_empty() {
                pending_text.start = start;
            }
            pending_text.end = end;
            continue;
        }
        if !pending_text.is_empty() {
            let content = &text[pending_text.clone()];
            if let Some(current) = element_stack.last_mut() {
                match entities.expand(content)? {
                    Cow::Owned(content) if content.contains('<') => {
                        let nodes = parse_expanded(&content, entities, depth + 1)?;
                        current.children.extend(nodes);
                    }
                    content if current.local_name() == "style" => {
                        let content = entities.decode_characters(content.into_owned());
                        current.children.push(Node::Text(content));
                    }
                    content => current.children.push(Node::Text(content.into_owned())),
                }
            } else if !content.trim().is_empty() {
                let position = position(text, pending_text.start as u64);
                return Err(format!("Text outside of the root element at {position}"));
            }
            pending_text = 0..0;
        }

        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                if element_stack.is_empty() && has_root {
                    let position = position(text, start as u64);
                    return Err(format!("More than one root element at {position}"));
                }
                has_root = true;
                let element = parse_tag(tag, entities)
                    .map_err(|error| format!("{error} at {}", position(text, start as u64)))?;
                element_stack.push(element);
                if matches!(event, Event::Empty(_)) {
                    close_element(&mut doc, element_stack);
                }
            }
            // The reader checks that the names match.
            Event::End(_) => close_element(&mut doc, element_stack),
            Event::Comment(_) => {
                let content = inner(raw, "<!--", "-->").to_string();
                push_node(&mut doc, element_stack, Node::Comment(content));
            }
            Event::CData(_) => {
                let content = inner(raw, "<![CDATA[", "]]>").to_string();
                push_node(&mut doc, element_stack, Node::Cdata(content));
            }
            Event::Decl(_) | Event::PI(_) => {
                let content = inner(raw, "<?", "?>");
                if matches!(event, Event::Decl(_)) {
                    let content = content.to_ascii_lowercase();
                    entities.is_ascii = content.contains("encoding") && !content.contains("utf-8");
                }
                let (target, content) = content
                    .split_once(|c: char| c.is_ascii_whitespace())
                    .unwrap_or((content, ""));
                let content = Some(content.trim())
                    .filter(|content| !content.is_empty())
                    .map(str::to_string);
                push_node(
                    &mut doc,
                    element_stack,
                    Node::ProcessingInstruction(target.to_string(), content),
                );
            }
            Event::DocType(_) => {
                if depth > 0 {
                    return Err("Unexpected DOCTYPE".to_string());
                }
                for declaration in entity_declarations(raw) {
                    entities.declare(declaration)?;
                }
                if let Some(content) = doctype_content(raw) {
                    push_node(&mut doc, element_stack, Node::Doctype(content));
                }
            }
            Event::Eof => break,
            Event::Text(_) | Event::GeneralRef(_) => unreachable!("handled above"),
        }
    }

    Ok((doc, has_root))
}

fn parse_tag(tag: &BytesStart, entities: &mut Entities) -> Result<Element, String> {
    let mut element = Element::new(checked_name(tag.name().as_ref())?);
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let name = checked_name(attribute.key.as_ref())?;
        let value: &str = &attribute.value;
        if value.contains('<') {
            return Err(format!("Unescaped < in the attribute {name}"));
        }
        let value = entities.expand_attribute(value)?.into_owned();
        let value = entities.decode_characters(value);
        element.attributes.insert(name, value);
    }
    Ok(element)
}

/// The reader takes anything up to the next space for a name.
fn checked_name(name: &str) -> Result<String, String> {
    let is_start = |c: char| c.is_alphabetic() || matches!(c, '_' | ':') || !c.is_ascii();
    let is_part = |c: char| is_start(c) || c.is_ascii_digit() || matches!(c, '-' | '.');
    if name.starts_with(is_start) && name.chars().all(is_part) {
        Ok(name.to_string())
    } else {
        Err(format!("Invalid name {name:?}"))
    }
}

fn inner<'a>(raw: &'a str, prefix: &str, suffix: &str) -> &'a str {
    let raw = raw.strip_prefix(prefix).unwrap_or(raw);
    raw.strip_suffix(suffix).unwrap_or(raw)
}

/// `line:column` of a byte offset, for error messages.
fn position(text: &str, offset: u64) -> String {
    let before = &text.as_bytes()[..text.len().min(offset as usize)];
    let line = before.iter().filter(|&&byte| byte == b'\n').count() + 1;
    let line_start = before.iter().rposition(|&byte| byte == b'\n');
    let column = String::from_utf8_lossy(&before[line_start.map_or(0, |idx| idx + 1)..])
        .chars()
        .count()
        + 1;
    format!("{line}:{column}")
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
    fn test_parse_expands_entities_with_elements() {
        let input = r##"<!DOCTYPE svg [
            <!ENTITY late "<g id='&id;'>&inner;</g>">
            <!ENTITY id "a">
            <!ENTITY inner "x <b/> &amp; y">
        ]><svg>1 &late; 2 &inner;<c/></svg>"##;
        let printed = printer::print(&parse(input).unwrap());
        let expected = r#"<svg>1 <g id="a">x <b/> &amp; y</g> 2 x <b/> &amp; y<c/></svg>"#;
        assert!(printed.ends_with(expected), "{printed}");
    }

    #[test]
    fn test_parse_rejects_wrong_entities_with_elements() {
        for (value, content) in [
            // Not closed, or closing something outside.
            ("<g>", "&e;"),
            ("</a><a>", "<a>&e;</a>"),
            // Elements in an attribute.
            ("<g/>", "<a b='&e;'/>"),
            ("<!DOCTYPE a><g/>", "&e;"),
            // Endless.
            ("<g>&e;&e;</g>", "&e;"),
        ] {
            let input = format!("<!DOCTYPE svg [<!ENTITY e \"{value}\">]><svg>{content}</svg>");
            assert!(parse(&input).is_err(), "{input}");
        }
    }

    #[test]
    fn test_parse_rejects_bombs_of_elements() {
        let mut input = String::from("<!DOCTYPE svg [ <!ENTITY a0 \"<g/>\">");
        // Declared in reverse, so that they are only expanded where they are used.
        for i in (1..10).rev() {
            let refs = format!("&a{};", i - 1).repeat(30);
            input.push_str(&format!(" <!ENTITY a{i} \"<g>{refs}</g>\">"));
        }
        input.push_str(" ]><svg>&a9;</svg>");
        assert!(parse(&input).is_err());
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

    #[test]
    fn test_parse_decodes_character_references() {
        let svg = "<svg id=\"&#1090;\" b=\"url(&#x23;a&#62;&#10;&#160;&#38;&#)\"><style>url(&#35;a)</style>&#35;</svg>";
        let decoded = "<svg id=\"\u{442}\" b=\"url(#a&#62;&#10;&#160;&#38;&#)\"><style>url(#a)</style>&#35;</svg>";
        assert_eq!(printer::print(&parse(svg).unwrap()), decoded);

        // Written with another encoding, the file can only have ASCII characters.
        let latin = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><svg id=\"&#1090;\"/>";
        assert_eq!(printer::print(&parse(latin).unwrap()), latin);
    }

    #[test]
    fn test_parse_keeps_text_as_written() {
        let input = "<svg a=\"x &gt; 'y'\"><text> a &amp; b &#10;c </text><b><![CDATA[<&]]></b><!-- c --><?p q?></svg>";
        let doc = parse(input).unwrap();
        assert_eq!(printer::print(&doc), input);

        let Node::Element(svg) = &doc.root[0] else {
            panic!("no root element");
        };
        let Node::Element(text) = &svg.children[0] else {
            panic!("no text element");
        };
        assert_eq!(text.children.len(), 1);
    }

    #[test]
    fn test_parse_doctype_with_tricky_subset() {
        let input = "<!DOCTYPE svg PUBLIC \"[a\" 'b' [ <!-- <!ENTITY a \"comment\"> --> <!ENTITY % a \"parameter\"> <!ELEMENT svg ANY> <!ENTITY a 'x > y'> <!ENTITY a \"second\"> ]><svg>&a;</svg>";
        let doc = parse(input).unwrap();
        assert!(printer::print(&doc).ends_with("<svg>x > y</svg>"));
    }

    #[test]
    fn test_parse_rejects_malformed_input() {
        for input in [
            "",
            "<!-- a -->",
            "<svg/>text",
            "<svg/><svg/>",
            "<svg a=1/>",
            "<svg a/>",
            "<svg a=\"1\" a=\"2\"/>",
            "<svg a=\"<\"/>",
            "<svg><+path/></svg>",
            "<svg><!-- </svg>",
            "<svg",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn test_parse_errors_have_a_position() {
        let error = parse("<svg>\n  <g a=\"<\"/></svg>").err().unwrap();
        assert!(error.ends_with("at 2:3"), "{error}");
    }

    #[test]
    fn test_parse_skips_byte_order_mark() {
        assert_eq!(
            printer::print(&parse("\u{feff}<svg>é</svg>").unwrap()),
            "<svg>é</svg>"
        );
    }
}
