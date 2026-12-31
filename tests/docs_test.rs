//! Checks docs/plugins.md: every plugin is described, and the examples show what really happens.
//! `UPDATE_DOCS=1 cargo test --test docs_test` writes the output of the examples.

use std::collections::BTreeSet;
use svgtidy::config::Config;
use svgtidy::optimize_with_options;
use svgtidy::pipeline::plugin_descriptors;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/plugins.md");
const WITH_PARAMETERS: [&str; 5] = [
    "prefixIds",
    "removeAttrs",
    "removeElementsByAttr",
    "addAttributesToSVGElement",
    "addClassesToSVGElement",
];

/// The content of the code blocks in this language, as ranges.
fn blocks(text: &str, language: &str) -> Vec<std::ops::Range<usize>> {
    let start = format!("```{language}\n");
    let mut found = Vec::new();
    let mut position = 0;
    while let Some(i) = text[position..].find(&start) {
        let from = position + i + start.len();
        let to = from + text[from..].find("```").expect("the block has an end");
        found.push(from..to);
        position = to + 3;
    }
    found
}

#[test]
fn plugin_documentation_is_up_to_date() {
    let docs = std::fs::read_to_string(FILE).unwrap();
    let mut updated = String::new();
    let mut names = BTreeSet::new();
    let mut without_effect = Vec::new();

    for (i, section) in docs.split("\n### ").enumerate() {
        if i == 0 {
            updated.push_str(section);
            continue;
        }
        let name = section.lines().next().unwrap();
        names.insert(name.to_string());
        let plugin = plugin_descriptors().iter().find(|p| p.name == name);
        let status = match plugin {
            Some(plugin) if plugin.enabled_by_default => "_On by default._",
            Some(_) => "_Off by default._",
            None => "_Runs if its parameters are set._",
        };
        assert!(section.contains(status), "{name}: {status}");

        // Only this plugin, with the parameters of the example.
        let parameters = blocks(section, "json").first().map(|r| &section[r.clone()]);
        let mut json: serde_json::Value =
            serde_json::from_str(parameters.unwrap_or("{}")).expect("the parameters are JSON");
        json["plugins"] = match plugin {
            Some(plugin) => serde_json::json!([plugin.name]),
            None => serde_json::json!([]),
        };
        let config = Config::from_json(&json.to_string()).unwrap();
        let [before, after] = blocks(section, "svg").try_into().expect("two examples");
        let output = optimize_with_options(section[before.clone()].trim(), &config.optimize);
        let output = output.unwrap();
        // Not only what the printer does.
        let nothing = Config::from_json(r#"{"plugins":[]}"#).unwrap().optimize;
        if output == optimize_with_options(section[before].trim(), &nothing).unwrap() {
            without_effect.push(name);
        }

        updated.push_str("\n### ");
        updated.push_str(&section[..after.start]);
        updated.push_str(output.trim_end());
        updated.push('\n');
        updated.push_str(&section[after.end..]);
    }

    assert!(without_effect.is_empty(), "no effect: {without_effect:?}");
    let all = plugin_descriptors().iter().map(|p| p.name);
    let all: BTreeSet<String> = all.chain(WITH_PARAMETERS).map(str::to_string).collect();
    assert_eq!(names, all);

    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(FILE, updated).unwrap();
    } else {
        assert_eq!(
            docs, updated,
            "run UPDATE_DOCS=1 cargo test --test docs_test"
        );
    }
}
