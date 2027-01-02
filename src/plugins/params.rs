//! Plugins that need to be told what to do. They run if their parameters are set.

use crate::plugins::collections::{
    find_all_ids, hash_references, is_idref_list_attr, timing_reference,
};
use crate::plugins::{CleanupIds, Plugin};
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct PluginParams {
    /// `cleanupIds`: which ids to keep. This one runs without parameters, too.
    pub cleanup_ids: CleanupIds,
    /// `prefixIds`: put this in front of all ids and class names, so that several SVGs can be
    /// inlined in one page.
    pub prefix_ids: Option<String>,
    /// `removeAttrs`: attributes to remove, as `attribute` or `element:attribute`, where `*`
    /// stands for any characters.
    pub remove_attrs: Vec<String>,
    /// `removeElementsByAttr`: remove elements with one of these ids or classes.
    pub remove_ids: Vec<String>,
    pub remove_classes: Vec<String>,
    /// `addAttributesToSVGElement`: names and values for the root `<svg>`. Existing attributes
    /// are kept.
    pub add_attributes: Vec<(String, String)>,
    /// `addClassesToSVGElement`
    pub add_classes: Vec<String>,
}

impl PluginParams {
    /// Checks everything that ends up in the markup.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(prefix) = &self.prefix_ids {
            if !is_name(prefix) || prefix.contains([':', '.']) {
                return Err(format!("prefixIds: not a valid prefix: {prefix:?}"));
            }
        }
        if let Some((name, _)) = self.add_attributes.iter().find(|(name, _)| !is_name(name)) {
            return Err(format!(
                "addAttributesToSVGElement: not a valid attribute name: {name:?}"
            ));
        }
        Ok(())
    }

    /// Runs before all other plugins, which may then find more to remove.
    pub(crate) fn apply_before(&self, doc: &mut Document) {
        if !self.remove_ids.is_empty() || !self.remove_classes.is_empty() {
            // The root element stays, whatever its id is.
            for node in &mut doc.root {
                if let Node::Element(root) = node {
                    remove_elements(&mut root.children, self);
                }
            }
        }
        if !self.remove_attrs.is_empty() {
            remove_attrs(&mut doc.root, &self.remove_attrs);
        }
    }

    /// Runs once, after all other plugins.
    pub(crate) fn apply_after(&self, doc: &mut Document) {
        if let Some(prefix) = &self.prefix_ids {
            PrefixIds { prefix }.apply(doc);
        }
        for node in &mut doc.root {
            if let Node::Element(elem) = node {
                if elem.name == "svg" {
                    self.extend_root(elem);
                }
            }
        }
    }

    fn extend_root(&self, svg: &mut Element) {
        for (name, value) in &self.add_attributes {
            if !svg.attributes.contains_key(name) {
                svg.attributes.insert(name.clone(), escape(value));
            }
        }
        if !self.add_classes.is_empty() {
            let old = svg.attributes.get("class").cloned().unwrap_or_default();
            let mut classes: Vec<String> = old.split_whitespace().map(str::to_string).collect();
            for class in self.add_classes.iter().flat_map(|c| c.split_whitespace()) {
                let class = escape(class);
                if !classes.contains(&class) {
                    classes.push(class);
                }
            }
            svg.attributes
                .insert("class".to_string(), classes.join(" "));
        }
    }
}

fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// Attribute values are kept the way they are written in the file. The printer takes care of `"`.
fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;")
}

fn remove_elements(nodes: &mut Vec<Node>, params: &PluginParams) {
    nodes.retain_mut(|node| {
        let Node::Element(elem) = node else {
            return true;
        };
        let has_id = elem
            .attributes
            .get("id")
            .is_some_and(|id| params.remove_ids.contains(id));
        let has_class = elem.attributes.get("class").is_some_and(|classes| {
            let mut classes = classes.split_whitespace();
            classes.any(|class| params.remove_classes.iter().any(|name| name == class))
        });
        remove_elements(&mut elem.children, params);
        !has_id && !has_class
    });
}

fn remove_attrs(nodes: &mut [Node], patterns: &[String]) {
    for node in nodes {
        if let Node::Element(elem) = node {
            let element = &elem.name;
            elem.attributes.retain(|name, _| {
                !patterns.iter().any(|pattern| {
                    // The attribute may have a namespace prefix itself, like `xlink:href`.
                    matches_pattern(pattern, name)
                        || pattern.split_once(':').is_some_and(|(e, attribute)| {
                            matches_pattern(e, element) && matches_pattern(attribute, name)
                        })
                })
            });
            remove_attrs(&mut elem.children, patterns);
        }
    }
}

/// Compares with a pattern in which `*` stands for any characters.
fn matches_pattern(pattern: &str, text: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut text) = text.strip_prefix(start) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let end = parts.pop().unwrap_or_default();
    for part in parts {
        match text.find(part) {
            Some(i) => text = &text[i + part.len()..],
            None => return false,
        }
    }
    text.ends_with(end)
}

struct PrefixIds<'a> {
    prefix: &'a str,
}

impl Plugin for PrefixIds<'_> {
    fn apply(&self, doc: &mut Document) {
        let mut ids = HashSet::new();
        find_all_ids(&doc.root, &mut ids);
        self.visit(&mut doc.root, &ids);
    }
}

impl PrefixIds<'_> {
    /// Names that have the prefix already are kept, so that doing it twice changes nothing.
    fn add(&self, name: &str) -> String {
        if name.starts_with(self.prefix) {
            name.to_string()
        } else {
            format!("{}{name}", self.prefix)
        }
    }

    fn visit(&self, nodes: &mut [Node], ids: &HashSet<String>) {
        for node in nodes {
            let Node::Element(elem) = node else { continue };
            for (name, value) in elem.attributes.iter_mut() {
                *value = self.attribute(name, value, ids);
            }
            if elem.local_name() == "style" {
                for child in &mut elem.children {
                    if let Node::Text(css) | Node::Cdata(css) = child {
                        *css = self.stylesheet(css, ids);
                    }
                }
            }
            self.visit(&mut elem.children, ids);
        }
    }

    fn attribute(&self, name: &str, value: &str, ids: &HashSet<String>) -> String {
        let add_to_id = |id: &str| {
            if ids.contains(id) {
                self.add(id)
            } else {
                id.to_string()
            }
        };
        let add_to_all = |f: &dyn Fn(&str) -> String| {
            let names: Vec<String> = value.split_whitespace().map(f).collect();
            names.join(" ")
        };
        match name {
            "id" => self.add(value),
            "class" => add_to_all(&|class| self.add(class)),
            "href" | "xlink:href" => match value.trim().strip_prefix('#') {
                Some(id) => format!("#{}", add_to_id(id)),
                None => value.to_string(),
            },
            "begin" | "end" => {
                let parts = value.split(';').map(|part| match timing_reference(part) {
                    Some(id) => format!("{}{}", add_to_id(id), &part.trim()[id.len()..]),
                    None => part.to_string(),
                });
                parts.collect::<Vec<_>>().join(";")
            }
            _ if is_idref_list_attr(name) => add_to_all(&add_to_id),
            _ => self.urls(value, ids),
        }
    }

    /// Changes the ids in `url(#id)`. A `#` elsewhere is a color.
    fn urls(&self, value: &str, ids: &HashSet<String>) -> String {
        let mut out = String::with_capacity(value.len());
        let mut copied = 0;
        for range in hash_references(value) {
            // `&quot;` is a quote, too.
            let id = value[range.clone()].trim_end_matches("&quot");
            let before = value[..range.start - 1].trim_end_matches("&quot;");
            let is_url = before
                .trim_end_matches(['"', '\'', ' '])
                .to_ascii_lowercase()
                .ends_with("url(");
            if is_url && ids.contains(id) {
                out.push_str(&value[copied..range.start]);
                out.push_str(&self.add(id));
                copied = range.start + id.len();
            }
        }
        out.push_str(&value[copied..]);
        out
    }

    fn stylesheet(&self, css: &str, ids: &HashSet<String>) -> String {
        let mut out = String::with_capacity(css.len());
        let mut start = 0;
        let mut chars = css.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            if c == '/' && css[i..].starts_with("/*") {
                let end = css[i + 2..].find("*/").map_or(css.len(), |n| i + n + 4);
                while chars.next_if(|(j, _)| *j < end).is_some() {}
            } else if matches!(c, '"' | '\'') {
                while chars.next().is_some_and(|(_, next)| next != c) {}
            } else if matches!(c, '{' | '}' | ';') {
                let part = &css[start..i];
                if c == '{' && !part.trim_start().starts_with('@') {
                    out.push_str(&self.selectors(part));
                } else {
                    out.push_str(&self.urls(part, ids));
                }
                out.push(c);
                start = i + 1;
            }
        }
        out.push_str(&self.urls(&css[start..], ids));
        out
    }

    /// Adds the prefix after each `.` and `#` outside of comments, strings and brackets.
    fn selectors(&self, selectors: &str) -> String {
        let mut out = String::with_capacity(selectors.len());
        let mut rest = selectors;
        while let Some(c) = rest.chars().next() {
            let skipped = match c {
                '/' if rest.starts_with("/*") => rest[2..].find("*/").map(|n| n + 4),
                '[' => rest.find(']').map(|n| n + 1),
                '.' | '#' => {
                    out.push(c);
                    rest = &rest[1..];
                    let is_name = |c: char| c.is_alphabetic() || matches!(c, '_' | '-' | '\\');
                    // Not in `50.5%` of @keyframes.
                    if rest.starts_with(is_name) && !rest.starts_with(self.prefix) {
                        out.push_str(self.prefix);
                    }
                    continue;
                }
                _ => None,
            };
            let length = skipped.unwrap_or(c.len_utf8());
            out.push_str(&rest[..length]);
            rest = &rest[length..];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parser, printer};

    fn run(params: PluginParams, input: &str) -> String {
        let mut doc = parser::parse(input).unwrap();
        params.apply_before(&mut doc);
        params.apply_after(&mut doc);
        let once = printer::print(&doc);
        params.apply_after(&mut doc);
        assert_eq!(printer::print(&doc), once, "twice changes nothing");
        once
    }

    #[test]
    fn test_patterns() {
        for (pattern, text, expected) in [
            ("fill", "fill", true),
            ("fill", "fill-rule", false),
            ("fill*", "fill-rule", true),
            ("*-rule", "fill-rule", true),
            ("d*-*b", "data-a-b", true),
            ("d*-*c", "data-a-b", false),
            ("*", "", true),
            ("aa*aa", "aaa", false),
        ] {
            assert_eq!(matches_pattern(pattern, text), expected, "{pattern} {text}");
        }
    }

    #[test]
    fn test_remove_attrs() {
        let params = PluginParams {
            remove_attrs: ["data-*", "path:fill", "xlink:href"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        };
        assert_eq!(
            run(
                params,
                r##"<svg fill="red" data-a="1"><path fill="red" d="M0 0"/><use xlink:href="#a"/></svg>"##
            ),
            r#"<svg fill="red"><path d="M0 0"/><use/></svg>"#
        );
    }

    #[test]
    fn test_remove_elements() {
        let params = PluginParams {
            remove_ids: vec!["a".into()],
            remove_classes: vec!["b".into()],
            ..Default::default()
        };
        assert_eq!(
            run(
                params,
                r#"<svg class="b"><g id="a"/><g id="b"/><g><g class="c b"/></g></svg>"#
            ),
            r#"<svg class="b"><g id="b"/><g/></svg>"#
        );
    }

    #[test]
    fn test_add_to_root() {
        let params = PluginParams {
            add_attributes: vec![
                ("role".into(), "a\"<&".into()),
                ("width".into(), "1".into()),
            ],
            add_classes: vec!["b".into(), "c d".into()],
            ..Default::default()
        };
        assert_eq!(
            run(params, r#"<svg width="9" class="a b"><svg/></svg>"#),
            r#"<svg width="9" class="a b c d" role="a&quot;&lt;&amp;"><svg/></svg>"#
        );
    }

    #[test]
    fn test_prefix_ids() {
        let params = || PluginParams {
            prefix_ids: Some("x-".into()),
            ..Default::default()
        };
        assert_eq!(
            run(
                params(),
                r##"<svg><a id="abc" class="c d"/><b fill="#abc" stroke="url(#abc)" style="fill:url('#abc')"/><use href="#abc"/><set begin="abc.click;1.5s"/><g aria-labelledby="abc z"/></svg>"##
            ),
            r##"<svg><a id="x-abc" class="x-c x-d"/><b fill="#abc" stroke="url(#x-abc)" style="fill:url('#x-abc')"/><use href="#x-abc"/><set begin="x-abc.click;1.5s"/><g aria-labelledby="x-abc z"/></svg>"##
        );
        assert_eq!(
            run(
                params(),
                r##"<svg><a id="abc"/><style>@import "a.b{";/* .a{} */.a,#abc.b[c=".d"]{fill:#abc;stroke:url(#abc)}@media (x:1.5){.a{r:.5}}@keyframes k{50.5%{r:1}}</style></svg>"##
            ),
            r##"<svg><a id="x-abc"/><style>@import "a.b{";/* .a{} */.x-a,#x-abc.x-b[c=".d"]{fill:#abc;stroke:url(#x-abc)}@media (x:1.5){.x-a{r:.5}}@keyframes k{50.5%{r:1}}</style></svg>"##
        );
    }

    #[test]
    fn test_validate() {
        let with_prefix = |prefix: &str| PluginParams {
            prefix_ids: Some(prefix.into()),
            ..Default::default()
        };
        assert!(with_prefix("icon-").validate().is_ok());
        assert!(with_prefix("").validate().is_err());
        assert!(with_prefix("a b").validate().is_err());
        let params = PluginParams {
            add_attributes: vec![("a><script".into(), String::new())],
            ..Default::default()
        };
        assert!(params.validate().is_err());
    }
}
