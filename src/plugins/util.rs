//! Helpers shared by several plugins.

use crate::math::{log10, power_of_ten};
use crate::plugins::convert_transform::transform_scale;
use crate::tree::{Element, Node};
use std::collections::{HashMap, HashSet};

/// Beyond this many decimal places an `f64` carries no more information, so rounding is skipped.
const MAX_PRECISION: usize = 15;

/// True if a value may contain `url(...)`, in any case or written with escapes.
pub fn may_have_url(value: &str) -> bool {
    value.contains('\\')
        || value
            .as_bytes()
            .windows(4)
            .any(|part| part.eq_ignore_ascii_case(b"url("))
}

/// Rounds `n` to `precision` decimal places. Never panics, whatever the precision.
pub fn round_to(n: f64, precision: usize) -> f64 {
    if precision > MAX_PRECISION || !n.is_finite() {
        return n;
    }
    let factor = power_of_ten(precision as i32);
    let rounded = (n * factor).round() / factor;
    if rounded.is_finite() {
        rounded
    } else {
        n
    }
}

/// Formats a number for SVG output: rounds to `precision`, prints `-0` as `0`, and drops
/// the leading zero of fractions (`0.5` → `.5`) when `strip_leading_zero` is set.
pub fn format_number(n: f64, precision: usize, strip_leading_zero: bool) -> String {
    let mut out = String::new();
    push_number(&mut out, n, precision, strip_leading_zero);
    out
}

/// Like `format_number`, at the end of `out`.
pub fn push_number(out: &mut String, n: f64, precision: usize, strip_leading_zero: bool) {
    if precision <= 9 {
        // Formatting the digits as an integer is several times faster than formatting a float.
        let scaled = (n * power_of_ten(precision as i32)).round();
        if scaled.abs() < 1e15 {
            return push_decimal(out, scaled as i64, precision, strip_leading_zero);
        }
    }
    // `+ 0.0` turns negative zero into positive zero.
    let s = (round_to(n, precision) + 0.0).to_string();
    match (s.strip_prefix("0."), s.strip_prefix("-0.")) {
        (Some(rest), _) if strip_leading_zero => out.extend([".", rest]),
        (_, Some(rest)) if strip_leading_zero => out.extend(["-.", rest]),
        _ => out.push_str(&s),
    }
}

/// Writes `scaled` / 10^`decimals`.
fn push_decimal(out: &mut String, scaled: i64, mut decimals: usize, strip_leading_zero: bool) {
    if scaled == 0 {
        out.push('0');
        return;
    }
    let mut rest = scaled.unsigned_abs();
    while decimals > 0 && rest % 10 == 0 {
        rest /= 10;
        decimals -= 1;
    }
    // From the last digit to the first; there are at most 16.
    let mut buffer = [0u8; 24];
    let mut start = buffer.len();
    let mut put = |byte: u8| {
        start -= 1;
        buffer[start] = byte;
    };
    let has_fraction = decimals > 0;
    while decimals > 0 {
        put(b'0' + (rest % 10) as u8);
        rest /= 10;
        decimals -= 1;
    }
    if has_fraction {
        put(b'.');
    }
    if rest == 0 && !strip_leading_zero {
        put(b'0');
    }
    while rest > 0 {
        put(b'0' + (rest % 10) as u8);
        rest /= 10;
    }
    if scaled < 0 {
        put(b'-');
    }
    out.extend(buffer[start..].iter().map(|&byte| byte as char));
}

/// Reads the numbers in path data and transform lists, which may follow each other without a
/// separator (`10-5`, `1.5.5`).
pub struct NumberLexer<'a> {
    input: &'a str,
    pub pos: usize,
}

impl<'a> NumberLexer<'a> {
    pub fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    pub fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.pos).copied()
    }

    pub fn skip_ws_comma(&mut self) {
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_whitespace() || c == b',')
        {
            self.pos += 1;
        }
    }

    fn skip_sign(&mut self) {
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
    }

    /// Reads a finite number.
    pub fn read_number(&mut self) -> Option<f64> {
        self.skip_ws_comma();
        let start = self.pos;
        let mut seen_dot = false;
        let mut seen_exp = false;
        self.skip_sign();
        while let Some(c) = self.peek() {
            match c {
                b'0'..=b'9' => self.pos += 1,
                b'.' if !seen_dot && !seen_exp => {
                    seen_dot = true;
                    self.pos += 1;
                }
                b'e' | b'E' if !seen_exp => {
                    seen_exp = true;
                    self.pos += 1;
                    self.skip_sign();
                }
                _ => break,
            }
        }
        let number: f64 = self.input[start..self.pos].parse().ok()?;
        number.is_finite().then_some(number)
    }

    pub fn read_point(&mut self, base_x: f64, base_y: f64) -> Option<(f64, f64)> {
        let x = self.read_number()?;
        let y = self.read_number()?;
        Some((base_x + x, base_y + y))
    }

    /// Reads an arc flag, a single `0` or `1` that needs no separator after it.
    pub fn read_flag(&mut self) -> Option<bool> {
        self.skip_ws_comma();
        let flag = match self.peek()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.pos += 1;
        Some(flag)
    }
}

/// Animation elements, which change attributes of their parent or of the element they `href`.
pub fn is_animation_element(name: &str) -> bool {
    matches!(
        name,
        "animate" | "animateColor" | "animateMotion" | "animateTransform" | "set"
    )
}

/// True if the element has an animation element as a direct child.
pub fn has_animation_child(elem: &Element) -> bool {
    elem.children
        .iter()
        .any(|child| matches!(child, Node::Element(c) if is_animation_element(&c.name)))
}

/// Ids of elements that some animation element targets through `href` / `xlink:href`.
pub fn animated_ids(nodes: &[Node]) -> HashSet<String> {
    let mut ids = HashSet::new();
    collect_animated_ids(nodes, &mut ids);
    ids
}

fn collect_animated_ids(nodes: &[Node], ids: &mut HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            if is_animation_element(&elem.name) {
                for attr in ["href", "xlink:href"] {
                    if let Some(id) = elem.attributes.get(attr).and_then(|v| v.strip_prefix('#')) {
                        ids.insert(id.to_string());
                    }
                }
            }
            collect_animated_ids(&elem.children, ids);
        }
    }
}

/// Presentation properties that some element passes on to others: set, as an attribute or in
/// `style`, on an element with child elements or on a `<use>`.
///
/// Removing a default value (`stroke="none"`, `stroke-width="1"`) is only safe for properties
/// that are not in here, because the element would inherit the other value instead.
pub struct InheritedProperties {
    names: HashSet<String>,
    /// With a stylesheet, any property may be set anywhere.
    has_stylesheet: bool,
}

impl InheritedProperties {
    pub fn collect(nodes: &[Node]) -> Self {
        let mut properties = Self {
            names: HashSet::new(),
            has_stylesheet: has_element(nodes, "style"),
        };
        properties.visit(nodes);
        properties
    }

    pub fn contains(&self, name: &str) -> bool {
        self.has_stylesheet || self.names.contains(name)
    }

    pub fn has_stylesheet(&self) -> bool {
        self.has_stylesheet
    }

    fn visit(&mut self, nodes: &[Node]) {
        for node in nodes {
            let Node::Element(elem) = node else { continue };
            let has_child_elements = elem.children.iter().any(|c| matches!(c, Node::Element(_)));
            if has_child_elements || elem.name == "use" {
                self.names.extend(elem.attributes.keys().cloned());
                if let Some(style) = elem.attributes.get("style") {
                    let names = style.split(';').filter_map(|d| d.split_once(':'));
                    self.names
                        .extend(names.map(|(name, _)| name.trim().to_string()));
                }
            }
            self.visit(&elem.children);
        }
    }
}

/// True if an element with this name exists anywhere in the tree.
pub fn has_element(nodes: &[Node], name: &str) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(elem) => elem.local_name() == name || has_element(&elem.children, name),
        _ => false,
    })
}

/// Splits CSS declarations (`fill:red;stroke:blue`) into names and values. Returns None for
/// anything that is not simple, which callers leave as it is.
pub fn parse_declarations(css: &str) -> Option<Vec<(String, String)>> {
    // Text is stored as written in the file, so the `;` of a reference like `&quot;` would be
    // taken for the end of a declaration.
    if css.contains('&') {
        return None;
    }

    let mut declarations = Vec::new();
    let mut start = 0;
    let mut paren_depth = 0usize;
    let mut quote: Option<char> = None;

    for (idx, ch) in css.char_indices() {
        if let Some(active_quote) = quote {
            if ch == active_quote {
                quote = None;
            }
            continue;
        }

        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.checked_sub(1)?,
            ';' if paren_depth == 0 => {
                parse_declaration(&css[start..idx], &mut declarations)?;
                start = idx + 1;
            }
            _ => {}
        }
    }

    if quote.is_some() || paren_depth != 0 {
        return None;
    }

    parse_declaration(&css[start..], &mut declarations)?;
    Some(declarations)
}

fn parse_declaration(raw: &str, declarations: &mut Vec<(String, String)>) -> Option<()> {
    let declaration = raw.trim();
    if declaration.is_empty() {
        return Some(());
    }

    let (key, value) = declaration.split_once(':')?;
    let (key, value) = (key.trim(), value.trim());
    if key.is_empty() || value.is_empty() {
        return None;
    }

    declarations.push((key.to_string(), value.to_string()));
    Some(())
}

/// The CSS in a `<style>` element, if it reads the same inside and outside of CDATA. Callers
/// parse it and write it back as plain text or into an attribute.
pub fn simple_style_text(children: &[Node]) -> Option<String> {
    let mut css = String::new();
    for child in children {
        let (Node::Text(text) | Node::Cdata(text)) = child else {
            return None;
        };
        css.push_str(text);
    }
    (!css.contains(['&', '<'])).then_some(css)
}

/// Properties that change the geometry of shapes, like the attributes of the same names.
pub const GEOMETRY: [&str; 8] = ["x", "y", "width", "height", "cx", "cy", "rx", "ry"];

/// True if CSS may set one of these properties on an element that has the attribute, too. CSS wins,
/// and whether a rule applies, such as one in `@media`, can't be told.
pub fn css_may_set(css: &str, names: &[&str]) -> bool {
    css.contains('\\')
        || css.contains("@import")
        || css.split(['{', '}', ';']).any(|declaration| {
            let Some((name, _)) = declaration.split_once(':') else {
                return false;
            };
            let name = name.rsplit("*/").next().unwrap_or(name).trim();
            name.eq_ignore_ascii_case("all") || names.iter().any(|n| n.eq_ignore_ascii_case(name))
        })
}

/// `css_may_set` for all `<style>` elements.
pub fn stylesheet_may_set(nodes: &[Node], names: &[&str]) -> bool {
    nodes.iter().any(|node| {
        let Node::Element(elem) = node else {
            return false;
        };
        let is_set = |child: &Node| {
            matches!(child, Node::Text(css) | Node::Cdata(css) if css_may_set(css, names))
        };
        (elem.local_name() == "style" && elem.children.iter().any(is_set))
            || stylesheet_may_set(&elem.children, names)
    })
}

/// `css_may_set` for the `style` attribute.
pub fn style_may_set(elem: &Element, names: &[&str]) -> bool {
    let style = elem.attributes.get("style");
    style.is_some_and(|css| css_may_set(css, names))
}

/// True if a stylesheet selects elements by a presentation attribute, as in `[fill="red"]`. Changing
/// or removing the attribute would change what is selected.
pub fn selectors_depend_on_attributes(selectors: &str) -> bool {
    selectors.split('[').skip(1).any(|selector| {
        let name = selector.trim_start();
        !["class", "id", "data-", "aria-"]
            .iter()
            .any(|other| name.starts_with(other))
    })
}

/// The selectors of all `<style>` elements, for checking what a stylesheet depends on.
/// Declarations are left out, so `stroke-linejoin` is not mistaken for a selector.
pub fn stylesheet_selectors(nodes: &[Node]) -> String {
    let mut selectors = String::new();
    collect_selectors(nodes, &mut selectors);
    selectors
}

fn collect_selectors(nodes: &[Node], selectors: &mut String) {
    for node in nodes {
        let Node::Element(elem) = node else { continue };
        if elem.local_name() == "style" {
            for child in &elem.children {
                let (Node::Text(css) | Node::Cdata(css)) = child else {
                    continue;
                };
                let css = css.replace("&gt;", ">");
                let blocks: Vec<&str> = css.split('{').collect();
                for block in &blocks[..blocks.len() - 1] {
                    let selector = block.rsplit(['}', ';']).next().unwrap_or(block);
                    selectors.push_str(selector);
                    selectors.push(' ');
                }
            }
        }
        collect_selectors(&elem.children, selectors);
    }
}

/// True if a stylesheet may select elements by one of these element names, or in a way that can
/// depend on the element name (attribute selectors, `:first-of-type`, ...).
pub fn selectors_depend_on_names(selectors: &str, names: &[&str]) -> bool {
    selectors.contains(['[', ':', '\\'])
        || selectors
            .split(|c: char| c.is_whitespace() || ",>+~.#|/".contains(c))
            .any(|word| names.contains(&word))
}

/// True if removing or adding an element may change which of its siblings a stylesheet selects.
pub fn selectors_depend_on_siblings(selectors: &str) -> bool {
    let pseudo_classes = [":first", ":last", ":nth", ":only", ":empty", ":has("];
    selectors.contains(['+', '~']) || pseudo_classes.iter().any(|name| selectors.contains(name))
}

/// How much elements are magnified by the transforms on them, around them, and on the `<use>`
/// elements that show them. Coordinates in a magnified element need more decimals.
pub struct Scales {
    uses: HashMap<String, f64>,
    /// The largest scale in a stylesheet. Any element could have it.
    stylesheet: f64,
}

impl Scales {
    pub fn collect(nodes: &[Node]) -> Self {
        let mut scales = Self {
            uses: HashMap::new(),
            stylesheet: stylesheet_scale(nodes),
        };
        // Another round for each level of `<use>` inside of used content, within reason.
        for _ in 0..3 {
            let mut uses = HashMap::new();
            scales.visit(nodes, 1.0, &mut uses);
            let done = uses == scales.uses;
            scales.uses = uses;
            if done {
                break;
            }
        }
        scales
    }

    fn visit(&self, nodes: &[Node], parent: f64, uses: &mut HashMap<String, f64>) {
        for node in nodes {
            let Node::Element(elem) = node else { continue };
            let scale = self.of(elem, parent);
            if elem.name == "use" && scale > 1.0 {
                let href = elem.attributes.get("href");
                let href = href.or_else(|| elem.attributes.get("xlink:href"));
                if let Some(id) = href.and_then(|href| href.trim().strip_prefix('#')) {
                    let used = uses.entry(id.to_string()).or_insert(scale);
                    *used = used.max(scale);
                }
            }
            self.visit(&elem.children, scale, uses);
        }
    }

    /// The scale inside of an element, given the one of its parent (1 for the root).
    pub fn of(&self, elem: &Element, parent: f64) -> f64 {
        let used = elem.attributes.get("id").and_then(|id| self.uses.get(id));
        let parent = used.map_or(parent, |scale| scale.max(parent));
        let parent = parent.max(self.stylesheet);
        // CSS replaces the attribute.
        if let Some(style) = elem.attributes.get("style") {
            if style.contains("transform") {
                return parent * css_scale(style);
            }
        }
        match elem.attributes.get("transform") {
            Some(transform) => parent * transform_scale(transform),
            None => parent,
        }
    }
}

/// The largest scale of the `transform` declarations in CSS, at least 1.
fn css_scale(css: &str) -> f64 {
    css.split(['{', '}', ';'])
        .filter_map(|declaration| declaration.split_once(':'))
        .filter(|(name, _)| name.trim().ends_with("transform"))
        .map(|(_, value)| transform_scale(value.trim()))
        .fold(1.0, f64::max)
}

fn stylesheet_scale(nodes: &[Node]) -> f64 {
    let scale = |node: &Node| match node {
        Node::Element(elem) if elem.local_name() == "style" => elem
            .children
            .iter()
            .map(|child| match child {
                Node::Text(css) | Node::Cdata(css) => css_scale(css),
                _ => 1.0,
            })
            .fold(1.0, f64::max),
        Node::Element(elem) => stylesheet_scale(&elem.children),
        _ => 1.0,
    };
    nodes.iter().map(scale).fold(1.0, f64::max)
}

/// How many more decimals coordinates need at this scale: one for each factor of ten.
pub fn extra_decimals(scale: f64) -> usize {
    if scale.is_finite() && scale >= 10.0 {
        ((log10(scale) + 1e-9) as usize).min(MAX_PRECISION)
    } else {
        0
    }
}

/// True if a stylesheet may depend on which element is whose child or sibling.
pub fn selectors_depend_on_structure(selectors: &str) -> bool {
    selectors.contains(['>', '+', '~', ':', '['])
}

/// Presentation attributes that children inherit.
pub fn is_inheritable(name: &str) -> bool {
    matches!(
        name,
        "clip-rule"
            | "color"
            | "color-interpolation"
            | "color-interpolation-filters"
            | "color-profile"
            | "color-rendering"
            | "cursor"
            | "direction"
            | "fill"
            | "fill-opacity"
            | "fill-rule"
            | "font"
            | "font-family"
            | "font-size"
            | "font-size-adjust"
            | "font-stretch"
            | "font-style"
            | "font-variant"
            | "font-weight"
            | "glyph-orientation-horizontal"
            | "glyph-orientation-vertical"
            | "image-rendering"
            | "kerning"
            | "letter-spacing"
            | "marker"
            | "marker-end"
            | "marker-mid"
            | "marker-start"
            | "pointer-events"
            | "shape-rendering"
            | "stroke"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-opacity"
            | "stroke-width"
            | "text-anchor"
            | "text-rendering"
            | "visibility"
            | "white-space"
            | "word-spacing"
            | "writing-mode"
    )
}

/// True if the element is animated, either by a child animation element or by one that
/// targets its id.
pub fn is_animated(elem: &Element, animated_ids: &HashSet<String>) -> bool {
    has_animation_child(elem)
        || elem
            .attributes
            .get("id")
            .is_some_and(|id| animated_ids.contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_number() {
        assert_eq!(format_number(0.5, 3, true), ".5");
        assert_eq!(format_number(-0.5, 3, true), "-.5");
        assert_eq!(format_number(0.5, 3, false), "0.5");
        assert_eq!(format_number(1.23456, 3, true), "1.235");
        assert_eq!(format_number(-0.0001, 3, true), "0");
        assert_eq!(format_number(-0.0, 3, true), "0");
    }

    #[test]
    fn test_format_number_agrees_with_float_formatting() {
        let mut seed = 1u64;
        for i in 0..200_000 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let size = [1.0, 100.0, 1e5, 1e-3][i % 4];
            let n = (seed as f64 / u64::MAX as f64 - 0.5) * size;
            let p = i % 10;
            let expected = (round_to(n, p) + 0.0).to_string();
            assert_eq!(
                format_number(n, p, false),
                expected,
                "{n} with {p} decimals"
            );
        }
        assert_eq!(format_number(1200.0, 3, true), "1200");
    }

    #[test]
    fn test_high_precision_does_not_panic() {
        assert_eq!(format_number(1.123456789, 10, true), "1.123456789");
        assert_eq!(format_number(1.5, 255, true), "1.5");
        assert_eq!(round_to(1e300, 12), 1e300);
    }
}
