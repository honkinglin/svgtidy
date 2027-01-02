//! What an element is painted with, as far as the document alone tells.

use crate::plugins::util::{has_element, may_have_url, parse_declarations};
use crate::tree::{Element, Node};

const PROPERTIES: [&str; 18] = [
    "clip-rule",
    "color",
    "fill",
    "fill-opacity",
    "fill-rule",
    "marker",
    "marker-end",
    "marker-mid",
    "marker-start",
    "paint-order",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
];

/// Inherited properties at one place in the document.
#[derive(Debug, Clone)]
pub struct Paint {
    values: [Option<String>; PROPERTIES.len()],
    /// More may be inherited than the ancestors say, from the `<use>` that shows the content.
    is_reused: bool,
    /// A stylesheet or an animation can set anything.
    is_unpredictable: bool,
    has_use: bool,
    has_marker: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Set(&'a str),
    /// Not set anywhere, so the initial value applies.
    Initial,
    Unknown,
}

impl Paint {
    pub fn root(nodes: &[Node]) -> Self {
        Self {
            values: Default::default(),
            is_reused: false,
            is_unpredictable: has_element(nodes, "style") || animates_paint(nodes),
            has_use: has_element(nodes, "use"),
            has_marker: has_element(nodes, "marker"),
        }
    }

    /// The properties of an element whose parent has these.
    pub fn enter(&self, elem: &Element) -> Self {
        let mut paint = self.clone();
        let is_definition = matches!(
            elem.name.as_str(),
            "defs" | "symbol" | "marker" | "pattern" | "clipPath" | "mask"
        );
        if is_definition || (self.has_use && elem.attributes.contains_key("id")) {
            paint.values = Default::default();
            paint.is_reused = true;
        }
        for (name, value) in &elem.attributes {
            paint.set(name, value);
        }
        if let Some(style) = elem.attributes.get("style") {
            match parse_declarations(style) {
                Some(declarations) => {
                    for (name, value) in declarations {
                        paint.set(&name, value.trim_end_matches("!important").trim());
                    }
                }
                None => paint.is_unpredictable = true,
            }
        }
        paint
    }

    fn set(&mut self, name: &str, value: &str) {
        if let Some(i) = PROPERTIES.iter().position(|property| *property == name) {
            if value != "inherit" {
                self.values[i] = Some(value.trim().to_string());
            }
        }
    }

    pub fn get(&self, name: &str) -> Value<'_> {
        let index = PROPERTIES.iter().position(|property| *property == name);
        let value = index.and_then(|i| self.values[i].as_deref());
        match value {
            _ if self.is_unpredictable => Value::Unknown,
            Some(value) => Value::Set(value),
            None if self.is_reused => Value::Unknown,
            None => Value::Initial,
        }
    }

    pub fn may_have_stroke(&self) -> bool {
        !matches!(self.get("stroke"), Value::Initial | Value::Set("none"))
    }

    pub fn may_have_fill(&self) -> bool {
        self.get("fill") != Value::Set("none")
    }

    pub fn may_have_markers(&self) -> bool {
        self.has_marker
            && ["marker", "marker-start", "marker-mid", "marker-end"]
                .iter()
                .any(|name| !matches!(self.get(name), Value::Initial | Value::Set("none")))
    }

    /// True for a fill or stroke that is known not to be a gradient or a pattern. Those are placed
    /// relative to the element, so they depend on its bounding box and transform.
    pub fn is_plain(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Initial => true,
            Value::Set(value) => !may_have_url(value) && !value.contains("var("),
            Value::Unknown => false,
        }
    }

    /// A property that is a number, without a unit other than `px`.
    pub fn number(&self, name: &str, initial: f64) -> Option<f64> {
        match self.get(name) {
            Value::Initial => Some(initial),
            Value::Set(value) => value.trim_end_matches("px").parse().ok(),
            Value::Unknown => None,
        }
    }

    pub fn has_no_dashes(&self) -> bool {
        matches!(
            self.get("stroke-dasharray"),
            Value::Initial | Value::Set("none")
        )
    }

    pub fn is_unpredictable(&self) -> bool {
        self.is_unpredictable
    }
}

fn animates_paint(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(elem) => {
            let name = elem.attributes.get("attributeName");
            name.is_some_and(|name| PROPERTIES.contains(&name.trim()))
                || animates_paint(&elem.children)
        }
        _ => false,
    })
}
