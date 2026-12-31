use crate::plugins::collections::find_all_ids;
use crate::plugins::util::{animated_ids, has_element, is_animated};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::{HashMap, HashSet};

/// Replaces paths that occur several times with `<use>`. Compression does the same for the size
/// of the download, and does it better, so this is off by default.
pub struct ReusePaths;

impl Plugin for ReusePaths {
    fn apply(&self, doc: &mut Document) {
        // A rule could match only some of the paths, or not match a <use>.
        if has_element(&doc.root, "style") {
            return;
        }
        let animated = animated_ids(&doc.root);
        let mut counts = HashMap::new();
        count_paths(&doc.root, &animated, &mut counts);
        counts.retain(|_, count| *count > 1);
        if counts.is_empty() {
            return;
        }
        let mut ids = HashSet::new();
        find_all_ids(&doc.root, &mut ids);
        let mut reuse = Reuse {
            counts,
            ids,
            next: 0,
            first: HashMap::new(),
        };
        reuse.replace(&mut doc.root);
    }
}

/// A path without the attributes that belong to one occurrence, if it can be reused.
fn key(elem: &Element, animated: Option<&HashSet<String>>) -> Option<String> {
    if elem.name != "path"
        || !elem.children.is_empty()
        || animated.is_some_and(|ids| is_animated(elem, ids))
    {
        return None;
    }
    let mut attributes: Vec<_> = elem.attributes.iter().filter(|(k, _)| *k != "id").collect();
    attributes.sort();
    Some(format!("{attributes:?}"))
}

fn count_paths(nodes: &[Node], animated: &HashSet<String>, counts: &mut HashMap<String, usize>) {
    for node in nodes {
        let Node::Element(elem) = node else { continue };
        if let Some(key) = key(elem, Some(animated)) {
            *counts.entry(key).or_default() += 1;
        }
        count_paths(&elem.children, animated, counts);
    }
}

struct Reuse {
    counts: HashMap<String, usize>,
    ids: HashSet<String>,
    next: usize,
    /// The id of the first path with these attributes.
    first: HashMap<String, String>,
}

impl Reuse {
    fn replace(&mut self, nodes: &mut [Node]) {
        for node in nodes {
            let Node::Element(elem) = node else { continue };
            // Each `<use>` inside of these would have to be allowed there.
            if matches!(elem.name.as_str(), "clipPath" | "font" | "glyph") {
                continue;
            }
            self.replace(&mut elem.children);

            let Some(key) = key(elem, None) else { continue };
            let Some(&count) = self.counts.get(&key) else {
                continue;
            };
            if let Some(id) = self.first.get(&key) {
                let mut element = Element::new("use");
                if let Some(own) = elem.attributes.get("id") {
                    element.attributes.insert("id".to_string(), own.clone());
                }
                element
                    .attributes
                    .insert("href".to_string(), format!("#{id}"));
                *elem = element;
                continue;
            }

            // `<path …/>` against ` id="a"` once and `<use href="#a"/>` for the others.
            let length: usize = elem
                .attributes
                .iter()
                .filter(|(name, _)| *name != "id")
                .map(|(name, value)| name.len() + value.len() + 4)
                .sum();
            let new_id = elem.attributes.get("id").cloned();
            let id = new_id.unwrap_or_else(|| self.new_id());
            let saved = (length + 7) * (count - 1);
            if saved <= (15 + id.len()) * (count - 1) + 6 + id.len() {
                continue;
            }
            elem.attributes.insert("id".to_string(), id.clone());
            self.first.insert(key, id);
        }
    }

    fn new_id(&mut self) -> String {
        loop {
            let id = format!("r{}", self.next);
            self.next += 1;
            if self.ids.insert(id.clone()) {
                return id;
            }
        }
    }
}
