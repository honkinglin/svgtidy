use crate::plugins::util::{parse_declarations, simple_style_text};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::{HashMap, HashSet};

pub struct InlineStyles;

impl Plugin for InlineStyles {
    fn apply(&self, doc: &mut Document) {
        let style_plans = collect_style_plans(&doc.root);
        if style_plans.is_empty() {
            return;
        }

        // A stylesheet that is not understood could override what is inlined.
        if style_plans.len() != count_style_elements(&doc.root) {
            return;
        }

        let selectors: HashSet<SimpleSelector> = style_plans
            .iter()
            .flat_map(|plan| {
                plan.rules
                    .iter()
                    .flat_map(|rule| rule.selectors.iter().cloned())
            })
            .collect();

        let matches = collect_selector_matches(&doc.root, &selectors);
        let rules: Vec<&StyleRule> = style_plans.iter().flat_map(|plan| &plan.rules).collect();
        let inlined = find_inlinable_rules(&rules, &matches);

        // The declarations of each element, with the specificity of the selector.
        let mut declarations: HashMap<Vec<usize>, Vec<(u32, Vec<(String, String)>)>> =
            HashMap::new();
        let mut inlined_classes: HashMap<Vec<usize>, Vec<String>> = HashMap::new();
        let mut remaining_classes = HashSet::new();

        for (rule, inlined) in rules.iter().zip(&inlined) {
            for selector in &rule.selectors {
                let class_name = selector_class_name(selector);
                if !inlined {
                    remaining_classes.extend(class_name.cloned());
                    continue;
                }
                let path = &matches[selector][0];
                declarations
                    .entry(path.clone())
                    .or_default()
                    .push((specificity(selector), rule.declarations.clone()));
                if let Some(name) = class_name {
                    inlined_classes
                        .entry(path.clone())
                        .or_default()
                        .push(name.clone());
                }
            }
        }

        let inline_actions: HashMap<Vec<usize>, Vec<Vec<(String, String)>>> = declarations
            .into_iter()
            .map(|(path, mut rule_sets)| {
                // The sort is stable: with equal specificity the later rule wins.
                rule_sets.sort_by_key(|(specificity, _)| *specificity);
                (path, rule_sets.into_iter().map(|(_, set)| set).collect())
            })
            .collect();

        let mut style_updates: HashMap<Vec<usize>, Option<String>> = HashMap::new();
        let mut inlined = inlined.iter();
        for plan in &style_plans {
            let remaining: String = plan
                .rules
                .iter()
                .zip(&mut inlined)
                .filter(|(_, inlined)| !**inlined)
                .map(|(rule, _)| format_rule(&rule.selectors, &rule.declarations))
                .collect();
            let update = (!remaining.is_empty()).then_some(remaining);
            style_updates.insert(plan.path.clone(), update);
        }

        apply_inline_actions(&mut doc.root, &inline_actions, &mut Vec::new());
        remove_inlined_classes(
            &mut doc.root,
            &inlined_classes,
            &remaining_classes,
            &mut Vec::new(),
        );
        rewrite_style_elements(&mut doc.root, &style_updates, &mut Vec::new());
    }
}

/// Which rules can move into `style` attributes. Those override every rule that stays in a
/// stylesheet, so an element takes either all of the rules that match it or none.
fn find_inlinable_rules(
    rules: &[&StyleRule],
    matches: &HashMap<SimpleSelector, Vec<Vec<usize>>>,
) -> Vec<bool> {
    let paths = |rule: &StyleRule| -> Vec<Vec<usize>> {
        let paths = rule.selectors.iter().filter_map(|s| matches.get(s));
        paths.flatten().cloned().collect()
    };

    // A rule for several elements would have to be repeated.
    let mut inlinable: Vec<bool> = rules
        .iter()
        .map(|rule| {
            let mut selectors = rule.selectors.iter();
            selectors.all(|s| matches.get(s).is_some_and(|paths| paths.len() == 1))
        })
        .collect();

    loop {
        let styled_by_stylesheet: HashSet<Vec<usize>> = rules
            .iter()
            .zip(&inlinable)
            .filter(|(_, inlinable)| !**inlinable)
            .flat_map(|(rule, _)| paths(rule))
            .collect();

        let mut changed = false;
        for (rule, inlinable) in rules.iter().zip(&mut inlinable) {
            if *inlinable && paths(rule).iter().any(|p| styled_by_stylesheet.contains(p)) {
                *inlinable = false;
                changed = true;
            }
        }
        if !changed {
            return inlinable;
        }
    }
}

fn count_style_elements(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Element(elem) if elem.local_name() == "style" => 1,
            Node::Element(elem) => count_style_elements(&elem.children),
            _ => 0,
        })
        .sum()
}

fn specificity(selector: &SimpleSelector) -> u32 {
    match selector {
        SimpleSelector::Tag(_) => 1,
        SimpleSelector::Class(_) => 10,
        SimpleSelector::TagClass(..) => 11,
        SimpleSelector::Id(_) => 100,
        SimpleSelector::TagId(..) => 101,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum SimpleSelector {
    Tag(String),
    Class(String),
    Id(String),
    TagClass(String, String),
    TagId(String, String),
}

struct StylePlan {
    path: Vec<usize>,
    rules: Vec<StyleRule>,
}

struct StyleRule {
    selectors: Vec<SimpleSelector>,
    declarations: Vec<(String, String)>,
}

fn collect_style_plans(nodes: &[Node]) -> Vec<StylePlan> {
    let mut plans = Vec::new();
    collect_style_plans_inner(nodes, &mut Vec::new(), &mut plans);
    plans
}

fn collect_style_plans_inner(nodes: &[Node], path: &mut Vec<usize>, plans: &mut Vec<StylePlan>) {
    for (index, node) in nodes.iter().enumerate() {
        path.push(index);

        if let Node::Element(elem) = node {
            if elem.local_name() == "style" {
                if let Some(plan) = build_style_plan(elem, path.clone()) {
                    plans.push(plan);
                }
            } else {
                collect_style_plans_inner(&elem.children, path, plans);
            }
        }

        path.pop();
    }
}

fn build_style_plan(elem: &Element, path: Vec<usize>) -> Option<StylePlan> {
    if !style_attrs_supported(elem) {
        return None;
    }

    let css = simple_style_text(&elem.children)?;
    let rules = parse_stylesheet(&css)?;
    if rules.is_empty() {
        return None;
    }

    Some(StylePlan { path, rules })
}

fn style_attrs_supported(elem: &Element) -> bool {
    match elem.attributes.len() {
        0 => true,
        1 => elem
            .attributes
            .get("type")
            .is_some_and(|value| value == "text/css"),
        _ => false,
    }
}

fn parse_stylesheet(css: &str) -> Option<Vec<StyleRule>> {
    let mut rules = Vec::new();
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut cursor = 0usize;

    while cursor < len {
        while cursor < len && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= len {
            break;
        }

        let selector_start = cursor;
        while cursor < len && bytes[cursor] != b'{' {
            cursor += 1;
        }
        if cursor >= len {
            return None;
        }

        let selector_raw = css[selector_start..cursor].trim();
        cursor += 1;
        let body_start = cursor;
        let mut depth = 1usize;
        let mut quote: Option<u8> = None;

        while cursor < len && depth > 0 {
            let byte = bytes[cursor];
            if let Some(active_quote) = quote {
                if byte == active_quote {
                    quote = None;
                }
                cursor += 1;
                continue;
            }

            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }

            cursor += 1;
        }

        if depth != 0 {
            return None;
        }

        let body_end = cursor - 1;
        let selectors = parse_selector_list(selector_raw)?;
        let declarations = parse_declarations(&css[body_start..body_end])?;
        if declarations.is_empty() {
            return None;
        }

        rules.push(StyleRule {
            selectors,
            declarations,
        });
    }

    Some(rules)
}

fn parse_selector_list(selector_text: &str) -> Option<Vec<SimpleSelector>> {
    let mut selectors = Vec::new();

    for raw in selector_text.split(',') {
        selectors.push(parse_simple_selector(raw)?);
    }

    (!selectors.is_empty()).then_some(selectors)
}

fn parse_simple_selector(selector: &str) -> Option<SimpleSelector> {
    let selector = selector.trim();
    if selector.is_empty()
        || selector.contains(',')
        || selector.contains(':')
        || selector.contains('[')
        || selector.contains(']')
        || selector.contains('>')
        || selector.contains('+')
        || selector.contains('~')
        || selector.chars().any(char::is_whitespace)
    {
        return None;
    }

    if let Some(name) = selector.strip_prefix('.') {
        return is_ident(name).then(|| SimpleSelector::Class(name.to_string()));
    }

    if let Some(name) = selector.strip_prefix('#') {
        return is_ident(name).then(|| SimpleSelector::Id(name.to_string()));
    }

    if let Some((tag, class)) = selector.split_once('.') {
        if selector[tag.len() + 1..].contains('.') || selector.contains('#') {
            return None;
        }
        return (is_ident(tag) && is_ident(class))
            .then(|| SimpleSelector::TagClass(tag.to_string(), class.to_string()));
    }

    if let Some((tag, id)) = selector.split_once('#') {
        if selector[tag.len() + 1..].contains('#') || selector.contains('.') {
            return None;
        }
        return (is_ident(tag) && is_ident(id))
            .then(|| SimpleSelector::TagId(tag.to_string(), id.to_string()));
    }

    is_ident(selector).then(|| SimpleSelector::Tag(selector.to_string()))
}

fn is_ident(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.'))
}

fn collect_selector_matches(
    nodes: &[Node],
    selectors: &HashSet<SimpleSelector>,
) -> HashMap<SimpleSelector, Vec<Vec<usize>>> {
    let mut matches = HashMap::new();
    collect_selector_matches_inner(nodes, selectors, &mut Vec::new(), &mut matches);
    matches
}

fn collect_selector_matches_inner(
    nodes: &[Node],
    selectors: &HashSet<SimpleSelector>,
    path: &mut Vec<usize>,
    matches: &mut HashMap<SimpleSelector, Vec<Vec<usize>>>,
) {
    for (index, node) in nodes.iter().enumerate() {
        path.push(index);

        if let Node::Element(elem) = node {
            for selector in selectors {
                if element_matches_selector(elem, selector) {
                    matches
                        .entry(selector.clone())
                        .or_default()
                        .push(path.clone());
                }
            }

            collect_selector_matches_inner(&elem.children, selectors, path, matches);
        }

        path.pop();
    }
}

fn element_matches_selector(elem: &Element, selector: &SimpleSelector) -> bool {
    match selector {
        SimpleSelector::Tag(name) => elem.local_name() == name,
        SimpleSelector::Class(name) => elem
            .attributes
            .get("class")
            .is_some_and(|classes| classes.split_whitespace().any(|class| class == name)),
        SimpleSelector::Id(name) => elem.attributes.get("id").is_some_and(|id| id == name),
        SimpleSelector::TagClass(tag, class) => {
            elem.local_name() == tag
                && elem
                    .attributes
                    .get("class")
                    .is_some_and(|classes| classes.split_whitespace().any(|value| value == class))
        }
        SimpleSelector::TagId(tag, id) => {
            elem.local_name() == tag && elem.attributes.get("id").is_some_and(|value| value == id)
        }
    }
}

fn selector_class_name(selector: &SimpleSelector) -> Option<&String> {
    match selector {
        SimpleSelector::Class(name) | SimpleSelector::TagClass(_, name) => Some(name),
        _ => None,
    }
}

fn apply_inline_actions(
    nodes: &mut Vec<Node>,
    actions: &HashMap<Vec<usize>, Vec<Vec<(String, String)>>>,
    path: &mut Vec<usize>,
) {
    for (index, node) in nodes.iter_mut().enumerate() {
        path.push(index);

        if let Node::Element(elem) = node {
            if let Some(rule_sets) = actions.get(path) {
                let mut declarations = Vec::new();
                for rule in rule_sets {
                    declarations.extend(rule.clone());
                }

                if let Some(existing) = elem.attributes.get("style").cloned() {
                    if let Some(existing_declarations) = parse_declarations(&existing) {
                        declarations.extend(existing_declarations);
                        elem.attributes
                            .insert("style".to_string(), format_style(&declarations));
                    } else {
                        let mut style = format_style(&declarations);
                        if !style.is_empty() && !existing.is_empty() {
                            style.push(';');
                        }
                        style.push_str(&existing);
                        elem.attributes.insert("style".to_string(), style);
                    }
                } else if !declarations.is_empty() {
                    elem.attributes
                        .insert("style".to_string(), format_style(&declarations));
                }
            }

            apply_inline_actions(&mut elem.children, actions, path);
        }

        path.pop();
    }
}

fn rewrite_style_elements(
    nodes: &mut Vec<Node>,
    updates: &HashMap<Vec<usize>, Option<String>>,
    path: &mut Vec<usize>,
) {
    let mut rewritten = Vec::with_capacity(nodes.len());

    for (index, mut node) in nodes.drain(..).enumerate() {
        path.push(index);

        let keep = match &mut node {
            Node::Element(elem) => {
                if let Some(update) = updates.get(path) {
                    match update {
                        Some(css) => {
                            elem.children.clear();
                            if !css.is_empty() {
                                elem.children.push(Node::Text(css.clone()));
                            }
                            true
                        }
                        None => false,
                    }
                } else {
                    rewrite_style_elements(&mut elem.children, updates, path);
                    true
                }
            }
            _ => true,
        };

        path.pop();

        if keep {
            rewritten.push(node);
        }
    }

    *nodes = rewritten;
}

fn remove_inlined_classes(
    nodes: &mut Vec<Node>,
    inlined_classes: &HashMap<Vec<usize>, Vec<String>>,
    remaining_classes: &HashSet<String>,
    path: &mut Vec<usize>,
) {
    for (index, node) in nodes.iter_mut().enumerate() {
        path.push(index);

        if let Node::Element(elem) = node {
            if let Some(class_names) = inlined_classes.get(path) {
                strip_class_names(elem, class_names, remaining_classes);
            }

            remove_inlined_classes(&mut elem.children, inlined_classes, remaining_classes, path);
        }

        path.pop();
    }
}

fn strip_class_names(
    elem: &mut Element,
    class_names: &[String],
    remaining_classes: &HashSet<String>,
) {
    let Some(class_attr) = elem.attributes.get("class").cloned() else {
        return;
    };

    let removable: HashSet<&str> = class_names
        .iter()
        .map(String::as_str)
        .filter(|name| !remaining_classes.contains(*name))
        .collect();
    if removable.is_empty() {
        return;
    }

    let kept: Vec<&str> = class_attr
        .split_whitespace()
        .filter(|class_name| !removable.contains(*class_name))
        .collect();

    if kept.is_empty() {
        elem.attributes.shift_remove("class");
    } else if kept.len() * 2 - 1 < class_attr.len() {
        elem.attributes.insert("class".to_string(), kept.join(" "));
    }
}

fn format_rule(selectors: &[SimpleSelector], declarations: &[(String, String)]) -> String {
    format!(
        "{}{{{}}}",
        selectors
            .iter()
            .map(format_selector)
            .collect::<Vec<_>>()
            .join(","),
        format_style(declarations)
    )
}

fn format_selector(selector: &SimpleSelector) -> String {
    match selector {
        SimpleSelector::Tag(name) => name.clone(),
        SimpleSelector::Class(name) => format!(".{name}"),
        SimpleSelector::Id(name) => format!("#{name}"),
        SimpleSelector::TagClass(tag, class) => format!("{tag}.{class}"),
        SimpleSelector::TagId(tag, id) => format!("{tag}#{id}"),
    }
}

fn format_style(declarations: &[(String, String)]) -> String {
    let declarations = prune_overridden_declarations(declarations);
    declarations
        .into_iter()
        .map(|(key, value)| format!("{key}:{value}"))
        .collect::<Vec<_>>()
        .join(";")
}

fn prune_overridden_declarations(declarations: &[(String, String)]) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let mut kept = Vec::with_capacity(declarations.len());

    for (key, value) in declarations.iter().rev() {
        if can_prune_declaration(key, value) {
            if seen.insert(key.clone()) {
                kept.push((key.clone(), value.clone()));
            }
        } else {
            kept.push((key.clone(), value.clone()));
        }
    }

    kept.reverse();
    kept
}

fn can_prune_declaration(key: &str, value: &str) -> bool {
    !key.starts_with("--") && !value.contains("!important")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_inline_unique_class_selector() {
        let input = "<svg><style>.a{fill:red}</style><rect class=\"a\"/></svg>";
        let expected = "<svg><rect style=\"fill:red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_existing_inline_style_keeps_precedence() {
        let input = "<svg><style>.a{fill:red;stroke:black}</style><rect class=\"a\" style=\"stroke: blue\"/></svg>";
        let expected = "<svg><rect style=\"fill:red;stroke:blue\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_important_declaration_when_merging_styles() {
        let input =
            "<svg><style>.a{stroke:black!important}</style><rect class=\"a\" style=\"stroke:blue\"/></svg>";
        let expected = "<svg><rect style=\"stroke:black!important;stroke:blue\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_do_not_inline_when_selector_matches_multiple_elements() {
        let input =
            "<svg><style>.a{fill:red}</style><rect class=\"a\"/><circle class=\"a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_do_not_inline_unsupported_selector() {
        let input = "<svg><style>g .a{fill:red}</style><g><rect class=\"a\"/></g></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_remove_only_inlined_rule() {
        let input = "<svg><style>.a{fill:red}.b{stroke:blue}</style><rect class=\"a\"/><rect class=\"b\"/><circle class=\"b\"/></svg>";
        let expected =
            "<svg><style>.b{stroke:blue}</style><rect style=\"fill:red\"/><rect class=\"b\"/><circle class=\"b\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_remove_inlined_class_from_multi_class_attr() {
        let input = "<svg><style>.a{fill:red}</style><rect class=\"a keep\"/></svg>";
        let expected = "<svg><rect class=\"keep\" style=\"fill:red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_class_when_same_selector_remains() {
        let input = "<svg><style>.a{fill:red}.a{stroke:blue}</style><rect class=\"a\"/><circle class=\"a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_inline_grouped_simple_selectors() {
        let input =
            "<svg><style>.a,.b{fill:red}</style><rect class=\"a\"/><circle class=\"b\"/></svg>";
        let expected = "<svg><rect style=\"fill:red\"/><circle style=\"fill:red\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_rule_with_several_matches() {
        let input = "<svg><style>.a,.b{fill:red}</style><rect class=\"a\"/><circle class=\"b\"/><path class=\"b\"/></svg>";
        let expected =
            "<svg><style>.a,.b{fill:red}</style><rect class=\"a\"/><circle class=\"b\"/><path class=\"b\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_inline_tag_class_selector() {
        let input =
            "<svg><style>rect.a{fill:red}</style><rect class=\"a\"/><circle class=\"a\"/></svg>";
        let expected = "<svg><rect style=\"fill:red\"/><circle class=\"a\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_inline_tag_id_selector() {
        let input =
            "<svg><style>rect#hero{fill:red}</style><rect id=\"hero\"/><circle id=\"hero\"/></svg>";
        let expected = "<svg><rect id=\"hero\" style=\"fill:red\"/><circle id=\"hero\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        InlineStyles.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }
}
