use crate::plugins::util::InheritedProperties;
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct ConvertColors;

impl Plugin for ConvertColors {
    fn apply(&self, doc: &mut Document) {
        let inherited = InheritedProperties::collect(&doc.root);
        convert_colors_in_nodes(&mut doc.root, &inherited);
    }
}

fn convert_colors_in_nodes(nodes: &mut Vec<Node>, inherited: &InheritedProperties) {
    for node in nodes {
        if let Node::Element(elem) = node {
            convert_element_colors(elem, inherited);
            convert_colors_in_nodes(&mut elem.children, inherited);
        }
    }
}

fn convert_element_colors(elem: &mut Element, inherited: &InheritedProperties) {
    // Attributes that contain colors
    let color_attrs = [
        "fill",
        "stroke",
        "color",
        "stop-color",
        "flood-color",
        "lighting-color",
    ];

    for attr in color_attrs {
        if let Some(val) = elem.attributes.get_mut(attr) {
            let new_val = convert_color(val);
            *val = new_val;
        }
    }

    // Black is the default, unless the element would inherit another color.
    if !inherited.contains("fill")
        && elem
            .attributes
            .get("fill")
            .is_some_and(|value| matches!(value.as_str(), "#000" | "black"))
    {
        elem.attributes.shift_remove("fill");
    }
}

pub(crate) fn convert_color(val: &str) -> String {
    let lower = val.to_lowercase();

    // 1. rgb() and hsl() without alpha -> #rrggbb. The whole value has to match: a paint can
    // also be `url(#a) rgb(0, 0, 0)`.
    static FUNCTION_RE: OnceLock<Regex> = OnceLock::new();
    let function_re = FUNCTION_RE.get_or_init(|| {
        let number = r"\s*(\d+(?:\.\d+)?)(%?)\s*";
        Regex::new(&format!(r"^\s*(rgb|hsl)\({number},{number},{number}\)\s*$")).unwrap()
    });

    if let Some(caps) = function_re.captures(&lower) {
        let number = |idx: usize| caps[idx].parse::<f64>().unwrap_or(0.0);
        let units = [&caps[3], &caps[5], &caps[7]];
        let numbers = [number(2), number(4), number(6)];
        let rgb = match (&caps[1], units) {
            ("rgb", ["", "", ""]) => Some(numbers),
            ("rgb", ["%", "%", "%"]) => Some(numbers.map(|n| n * 255.0 / 100.0)),
            ("hsl", ["", "%", "%"]) => Some(hsl_to_rgb(numbers)),
            _ => None,
        };
        if let Some(rgb) = rgb {
            let [r, g, b] = rgb.map(|n| n.round().clamp(0.0, 255.0) as u8);
            return to_hex(r, g, b);
        }
    }

    // 2. Named color to Hex
    // Basic list of common colors that are shorter in Hex (or commonly used)
    // Detailed list from SVGO commonly converts long names to hex.
    // e.g. "black" -> "#000", "white" -> "#fff"
    // "red" -> "#f00" (same length, but hex preferred often for consistency)
    // "rebeccapurple" -> "#663399"

    static COLORS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let colors = COLORS.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert("black", "#000");
        m.insert("white", "#fff");
        m.insert("red", "#f00");
        m.insert("green", "#008000"); // #008000 is longer than green? No. 7 chars vs 5. Wait. #008000 is 7. green is 5.
                                      // Actually SVGO checks length.
        m.insert("blue", "#00f");
        m.insert("yellow", "#ff0");
        m.insert("cyan", "#0ff");
        m.insert("magenta", "#f0f");
        m.insert("gray", "#808080"); // 7 vs 4.
        m.insert("grey", "#808080");
        m.insert("rebeccapurple", "#663399");
        // ... add more if needed
        m
    });

    if let Some(hex) = colors.get(lower.as_str()) {
        if hex.len() <= lower.len() {
            return hex.to_string();
        }
    }

    // 3. #RRGGBB to #RGB
    // e.g. #aa33cc -> #a3c
    if lower.starts_with('#') && lower.len() == 7 {
        let chars: Vec<char> = lower.chars().collect();
        if chars[1] == chars[2] && chars[3] == chars[4] && chars[5] == chars[6] {
            return format!("#{}{}{}", chars[1], chars[3], chars[5]);
        }
    }

    val.to_string()
}

/// Hue in degrees, saturation and lightness in percent; the result is in 0..=255.
fn hsl_to_rgb([hue, saturation, lightness]: [f64; 3]) -> [f64; 3] {
    let s = saturation.min(100.0) / 100.0;
    let l = lightness.min(100.0) / 100.0;
    [0.0, 8.0, 4.0].map(|offset| {
        let k = (offset + hue / 30.0) % 12.0;
        let a = s * l.min(1.0 - l);
        (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
    })
}

fn to_hex(r: u8, g: u8, b: u8) -> String {
    let hex = format!("#{:02x}{:02x}{:02x}", r, g, b);
    // Try minimize
    let chars: Vec<char> = hex.chars().collect();
    if chars[1] == chars[2] && chars[3] == chars[4] && chars[5] == chars[6] {
        return format!("#{}{}{}", chars[1], chars[3], chars[5]);
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_convert_rgb() {
        let input = "<svg fill=\"rgb(255, 0, 0)\"></svg>";
        let expected = "<svg fill=\"#f00\"/>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_convert_named() {
        let input = "<svg stroke=\"black\" fill=\"rebeccapurple\"></svg>";
        let expected = "<svg stroke=\"#000\" fill=\"#663399\"/>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_minimize_hex() {
        let input = "<svg fill=\"#ff00ff\"></svg>";
        let expected = "<svg fill=\"#f0f\"/>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_ignore_valid_short() {
        let input = "<svg fill=\"red\"></svg>";
        // red is #f00 (4 chars). red is 3 chars. Keep red.
        // My map had red -> #f00. wait.
        // Logic: if hex.len() < lower.len(). #f00 is 4. red is 3. So keep red.
        let expected = "<svg fill=\"red\"/>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);

        // Wait, "red" is shorter than "#f00"? No. "red" is 3. "#f00" is 4.
        // Correct.

        // "black" (5) -> "#000" (4). Convert.
    }

    #[test]
    fn test_convert_equal_length_named_color() {
        let input = "<svg stroke=\"blue\"></svg>";
        let expected = "<svg stroke=\"#00f\"/>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_default_black_fill_without_inherited_fill() {
        let input = "<svg><path fill=\"black\"/></svg>";
        let expected = "<svg><path/></svg>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_black_fill_when_parent_sets_fill() {
        let input = "<svg><g fill=\"red\"><path fill=\"black\"/></g></svg>";
        let expected = "<svg><g fill=\"red\"><path fill=\"#000\"/></g></svg>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_black_fill_when_style_element_exists() {
        let input = "<svg><style>path{fill:red}</style><path fill=\"black\"/></svg>";
        let expected = "<svg><style>path{fill:red}</style><path fill=\"#000\"/></svg>";
        let mut doc = parser::parse(input).unwrap();
        ConvertColors.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_convert_color_functions() {
        for (input, expected) in [
            ("rgb(100%, 0%, 50%)", "#ff0080"),
            ("RGB(300, 0, 0)", "#f00"),
            ("hsl(120, 100%, 50%)", "#0f0"),
            ("hsl(210, 50%, 40%)", "#369"),
            ("hsl(0, 0%, 100%)", "#fff"),
            // Not valid, or not only a color.
            ("rgb(100%, 0, 0)", "rgb(100%, 0, 0)"),
            ("url(#a) rgb(255, 0, 0)", "url(#a) rgb(255, 0, 0)"),
            ("rgba(255, 0, 0, .5)", "rgba(255, 0, 0, .5)"),
        ] {
            assert_eq!(convert_color(input), expected, "{input}");
        }
    }
}
