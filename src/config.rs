//! Options as JSON: a `svgtidy.config.json` file, or the options object of the JavaScript API.
//! Configurations for SVGO are understood, too, as far as the plugins have the same parameters.

use crate::pipeline::{plugin_descriptors, unknown_plugin_names, OptimizeOptions};
use crate::plugins::PluginParams;
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Everything a configuration can set.
#[derive(Debug, Clone, Default)]
pub struct Config {
    pub optimize: OptimizeOptions,
    /// Indent the output.
    pub pretty: bool,
    /// JavaScript only: throw if the input is invalid.
    pub strict: bool,
}

/// The options of the command line, which win over the ones in a configuration file. In Rust so that
/// the program and the command in the npm package can't differ.
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub preset: Option<String>,
    pub precision: Option<u8>,
    pub enable: Vec<String>,
    pub disable: Vec<String>,
    pub prefix_ids: Option<String>,
    pub remove_attrs: Vec<String>,
    /// `#id` or `.class`.
    pub remove_elements: Vec<String>,
    /// `NAME=VALUE`.
    pub add_attribute: Vec<String>,
    pub add_class: Vec<String>,
    pub pretty: bool,
}

/// The names of the presets, see [`apply_preset`].
pub const PRESETS: [&str; 3] = ["safe", "default", "aggressive"];

/// What `safe` leaves out: everything that scripts, styles or people could notice who work with
/// the elements of the image and not only look at it.
const NOT_SAFE: [&str; 18] = [
    "removeTitle",
    "removeDesc",
    "removeScriptElement",
    "cleanupIds",
    "inlineStyles",
    "mergeStyles",
    "removeHiddenElems",
    "removeUselessDefs",
    "removeEmptyContainers",
    "removeEmptyText",
    "convertShapeToPath",
    "convertEllipseToCircle",
    "convertOneStopGradients",
    "mergePaths",
    "collapseGroups",
    "moveElemsAttrsToGroup",
    "moveGroupAttrsToElems",
    "sortDefsChildren",
];

/// What `aggressive` adds. All of it looks the same in current browsers.
const AGGRESSIVE: [&str; 4] = [
    "removeXlink",
    "removeOffCanvasPaths",
    "reusePaths",
    "convertStyleToAttrs",
];

/// Plugins that only run if they get parameters.
const PARAMETER_PLUGINS: [&str; 5] = [
    "prefixIds",
    "removeAttrs",
    "removeElementsByAttr",
    "addAttributesToSVGElement",
    "addClassesToSVGElement",
];

const OPTIONS: [&str; 17] = [
    "preset",
    "plugins",
    "precision",
    "floatPrecision",
    "multipass",
    "enable",
    "disable",
    "cleanupIds",
    "prefixIds",
    "removeAttrs",
    "removeElementsByAttr",
    "addAttributesToSVGElement",
    "addClassesToSVGElement",
    "pretty",
    "js2svg",
    "strict",
    "$schema",
];

type Object = Map<String, Value>;

impl Overrides {
    /// From an object with the names of the command line options.
    pub(crate) fn from_json(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let object = value.as_object().ok_or("options must be an object")?;
        Ok(Self {
            preset: string(object, "preset")?,
            precision: precision(object, "precision")?.map(|precision| precision as u8),
            enable: strings(object, "enable")?,
            disable: strings(object, "disable")?,
            prefix_ids: string(object, "prefix-ids")?,
            remove_attrs: strings(object, "remove-attrs")?,
            remove_elements: strings(object, "remove-elements")?,
            add_attribute: strings(object, "add-attribute")?,
            add_class: strings(object, "add-class")?,
            pretty: boolean(object, "pretty")?.unwrap_or(false),
        })
    }

    fn add_params(&self, params: &mut PluginParams) -> Result<(), String> {
        if let Some(prefix) = &self.prefix_ids {
            params.prefix_ids = Some(prefix.clone());
        }
        params.remove_attrs.extend(self.remove_attrs.clone());
        params.add_classes.extend(self.add_class.clone());
        for selector in &self.remove_elements {
            if let Some(id) = selector.strip_prefix('#') {
                params.remove_ids.push(id.to_string());
            } else if let Some(class) = selector.strip_prefix('.') {
                params.remove_classes.push(class.to_string());
            } else {
                return Err(format!(
                    "--remove-elements needs #id or .class, not {selector:?}"
                ));
            }
        }
        for attribute in &self.add_attribute {
            let (name, value) = attribute
                .split_once('=')
                .ok_or_else(|| format!("--add-attribute needs NAME=VALUE, not {attribute:?}"))?;
            // Instead of the one from the configuration file.
            params.add_attributes.retain(|(other, _)| other != name);
            let attribute = (name.to_string(), value.to_string());
            params.add_attributes.push(attribute);
        }
        params.validate()
    }
}

impl Config {
    #[doc(hidden)]
    pub fn apply(&mut self, overrides: &Overrides) -> Result<(), String> {
        self.pretty |= overrides.pretty;
        let options = &mut self.optimize;
        if let Some(preset) = &overrides.preset {
            // Replaces the plugins that the file turns on and off.
            let defaults = OptimizeOptions::default();
            options.enable = defaults.enable;
            options.disable = defaults.disable;
            apply_preset(options, preset)?;
        }
        if let Some(precision) = overrides.precision {
            options.precision = precision as usize;
            options.precisions.clear();
        }
        for name in &overrides.enable {
            options.disable.remove(name);
            options.enable.insert(name.clone());
        }
        options.disable.extend(overrides.disable.iter().cloned());
        let unknown = unknown_plugin_names(options);
        if !unknown.is_empty() {
            return Err(format!("Unknown plugin(s): {}", unknown.join(", ")));
        }
        overrides.add_params(&mut options.params)
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
        Self::from_value(&value)
    }

    fn from_value(value: &Value) -> Result<Self, String> {
        let object = value.as_object().ok_or("options must be an object")?;
        check_names(object, &OPTIONS, "unknown option: ")?;

        let mut config = Config::default();
        let options = &mut config.optimize;
        if let Some(preset) = string(object, "preset")? {
            if get(object, "plugins").is_some() {
                return Err("preset and plugins can't be used together".into());
            }
            apply_preset(options, &preset)?;
        }
        if let Some(plugins) = get(object, "plugins") {
            read_plugins(options, plugins)?;
        }

        // SVGO's name for it.
        for name in ["floatPrecision", "precision"] {
            if let Some(precision) = precision(object, name)? {
                options.precision = precision;
            }
        }
        if let Some(multipass) = boolean(object, "multipass")? {
            options.multipass = multipass;
        }
        for name in strings(object, "enable")? {
            let name = plugin_name(&name)?;
            options.disable.remove(name);
            options.enable.insert(name.to_string());
        }
        for name in strings(object, "disable")? {
            options.disable.insert(plugin_name(&name)?.to_string());
        }
        read_parameters(&mut options.params, object)?;
        options.params.validate()?;

        if let Some(printing) = self::object(object, "js2svg")? {
            check_names(printing, &["pretty"], "js2svg: unsupported option: ")?;
            config.pretty = boolean(printing, "pretty")?.unwrap_or(false);
        }
        config.pretty = boolean(object, "pretty")?.unwrap_or(config.pretty);
        config.strict = boolean(object, "strict")?.unwrap_or(false);
        Ok(config)
    }
}

/// Turns plugins on and off:
///
/// - `safe` keeps all elements, ids, titles and descriptions, for images that scripts or styles
///   work with.
/// - `default` is what runs without any options.
/// - `aggressive` adds plugins whose output needs a current browser, and rounds to 2 decimals.
pub fn apply_preset(options: &mut OptimizeOptions, name: &str) -> Result<(), String> {
    let set = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    match name {
        "safe" => options.disable = set(&NOT_SAFE),
        "default" => {}
        "aggressive" => {
            options.enable = set(&AGGRESSIVE);
            options.precision = 2;
        }
        _ => {
            let presets = PRESETS.join(", ");
            return Err(format!("unknown preset: {name} (there are {presets})"));
        }
    }
    Ok(())
}

/// The name of a plugin here, also for its name in SVGO.
fn plugin_name(name: &str) -> Result<&str, String> {
    let name = match name {
        "removeScripts" => "removeScriptElement",
        "cleanupIDs" => "cleanupIds",
        _ => name,
    };
    if plugin_descriptors().iter().any(|p| p.name == name) {
        Ok(name)
    } else if PARAMETER_PLUGINS.contains(&name) {
        Err(format!(
            "{name} needs parameters: set the option {name} instead"
        ))
    } else {
        Err(format!("unknown plugin(s): {name}"))
    }
}

/// `plugins` as in SVGO: only what is in the list runs. The order does not matter, since there is
/// one that works best.
fn read_plugins(options: &mut OptimizeOptions, value: &Value) -> Result<(), String> {
    let list = value.as_array().ok_or("plugins must be an array")?;
    let mut active: HashSet<&str> = HashSet::new();
    for item in list {
        let (name, params) = match item {
            Value::String(name) => (name.as_str(), None),
            Value::Object(plugin) => {
                check_names(plugin, &["name", "params"], "plugins: unknown property: ")?;
                let name = plugin.get("name").and_then(Value::as_str);
                let name = name.ok_or("plugins: each plugin needs a name")?;
                (name, object(plugin, "params")?)
            }
            _ => return Err("plugins must contain names and objects".into()),
        };

        if name == "preset-default" {
            let defaults = plugin_descriptors().iter().filter(|p| p.enabled_by_default);
            active.extend(defaults.map(|p| p.name));
            let Some(params) = params else { continue };
            check_names(
                params,
                &["overrides", "floatPrecision"],
                "preset-default: unknown parameter: ",
            )?;
            if let Some(precision) = precision(params, "floatPrecision")? {
                options.precision = precision;
            }
            for (name, value) in object(params, "overrides")?.into_iter().flatten() {
                let name = plugin_name(name)?;
                match value {
                    Value::Bool(false) => {
                        active.remove(name);
                    }
                    Value::Bool(true) => {}
                    Value::Object(params) => read_plugin_params(options, name, params)?,
                    _ => return Err(format!("overrides.{name} must be false or an object")),
                }
            }
        } else if PARAMETER_PLUGINS.contains(&name) {
            let params = params.ok_or_else(|| format!("{name} needs params"))?;
            read_svgo_parameters(&mut options.params, name, params)?;
        } else {
            let name = plugin_name(name)?;
            // The name with the lifetime of the list of plugins.
            active.extend(
                plugin_descriptors()
                    .iter()
                    .map(|p| p.name)
                    .filter(|n| *n == name),
            );
            if let Some(params) = params {
                read_plugin_params(options, name, params)?;
            }
        }
    }
    for plugin in plugin_descriptors() {
        if active.contains(plugin.name) {
            options.enable.insert(plugin.name.to_string());
        } else {
            options.disable.insert(plugin.name.to_string());
        }
    }
    Ok(())
}

fn read_plugin_params(
    options: &mut OptimizeOptions,
    name: &str,
    params: &Object,
) -> Result<(), String> {
    let prefix = format!("{name}: unsupported parameter: ");
    match name {
        "cleanupIds" => read_cleanup_ids(&mut options.params, params),
        "convertPathData" | "convertTransform" | "cleanupNumericValues" | "cleanupListOfValues" => {
            check_names(params, &["floatPrecision"], &prefix)?;
            if let Some(precision) = precision(params, "floatPrecision")? {
                options.precisions.insert(name.to_string(), precision);
            }
            Ok(())
        }
        _ => check_names(params, &[], &prefix),
    }
}

fn read_cleanup_ids(params: &mut PluginParams, object: &Object) -> Result<(), String> {
    check_names(
        object,
        &["preserve", "preservePrefixes", "remove", "minify"],
        "cleanupIds: unsupported parameter: ",
    )?;
    let ids = &mut params.cleanup_ids;
    ids.preserve = strings(object, "preserve")?.into_iter().collect();
    ids.preserve_prefixes = strings(object, "preservePrefixes")?;
    ids.remove = boolean(object, "remove")?.unwrap_or(true);
    ids.minify = boolean(object, "minify")?.unwrap_or(true);
    Ok(())
}

/// The options that are named after plugins.
fn read_parameters(params: &mut PluginParams, options: &Object) -> Result<(), String> {
    if let Some(ids) = object(options, "cleanupIds")? {
        read_cleanup_ids(params, ids)?;
    }
    if let Some(prefix) = string(options, "prefixIds")? {
        params.prefix_ids = Some(prefix);
    }
    params.remove_attrs.extend(strings(options, "removeAttrs")?);
    if let Some(remove) = object(options, "removeElementsByAttr")? {
        read_remove_elements(params, remove)?;
    }
    if let Some(attributes) = object(options, "addAttributesToSVGElement")? {
        read_attributes(params, attributes)?;
    }
    let classes = strings(options, "addClassesToSVGElement")?;
    params.add_classes.extend(classes);
    Ok(())
}

fn read_remove_elements(params: &mut PluginParams, remove: &Object) -> Result<(), String> {
    check_names(
        remove,
        &["id", "class"],
        "removeElementsByAttr only supports id and class, not ",
    )?;
    params.remove_ids.extend(strings(remove, "id")?);
    params.remove_classes.extend(strings(remove, "class")?);
    Ok(())
}

fn read_attributes(params: &mut PluginParams, attributes: &Object) -> Result<(), String> {
    for (name, value) in attributes {
        let value = value
            .as_str()
            .ok_or_else(|| format!("addAttributesToSVGElement.{name} must be a string"))?;
        params
            .add_attributes
            .push((name.clone(), value.to_string()));
    }
    Ok(())
}

/// The same parameters, the way SVGO spells them.
fn read_svgo_parameters(
    params: &mut PluginParams,
    name: &str,
    object: &Object,
) -> Result<(), String> {
    let prefix = format!("{name}: unsupported parameter: ");
    match name {
        "prefixIds" => {
            check_names(object, &["prefix", "delim"], &prefix)?;
            let prefix = string(object, "prefix")?.ok_or("prefixIds needs a prefix")?;
            let delimiter = string(object, "delim")?.unwrap_or_else(|| "__".into());
            params.prefix_ids = Some(prefix + &delimiter);
        }
        "removeAttrs" => {
            check_names(object, &["attrs"], &prefix)?;
            for pattern in strings(object, "attrs")? {
                params.remove_attrs.extend(expand_pattern(&pattern)?);
            }
        }
        "removeElementsByAttr" => read_remove_elements(params, object)?,
        "addAttributesToSVGElement" => {
            check_names(object, &["attribute", "attributes"], &prefix)?;
            let one = get(object, "attribute").into_iter();
            let many = get(object, "attributes").and_then(Value::as_array);
            for attribute in one.chain(many.into_iter().flatten()) {
                match attribute {
                    Value::String(name) => {
                        params.add_attributes.push((name.clone(), String::new()));
                    }
                    Value::Object(attributes) => read_attributes(params, attributes)?,
                    _ => return Err(format!("{name}: attributes must be strings or objects")),
                }
            }
        }
        "addClassesToSVGElement" => {
            check_names(object, &["className", "classNames"], &prefix)?;
            params.add_classes.extend(strings(object, "className")?);
            params.add_classes.extend(strings(object, "classNames")?);
        }
        _ => unreachable!("{name} is not in PARAMETER_PLUGINS"),
    }
    Ok(())
}

/// SVGO's patterns are regular expressions, `element:attribute:value`. The common ones can be
/// written with `*`: `(fill|stroke)`, `data-.*`, `path:fill:.*`.
fn expand_pattern(pattern: &str) -> Result<Vec<String>, String> {
    if let Some((before, rest)) = pattern.split_once('(') {
        if let Some((choices, after)) = rest.split_once(')') {
            let expanded = choices
                .split('|')
                .map(|choice| expand_pattern(&format!("{before}{choice}{after}")));
            return Ok(expanded.collect::<Result<Vec<_>, _>>()?.concat());
        }
    }
    let simple = pattern.replace(".*", "*");
    let simple = simple.trim_start_matches('^').trim_end_matches('$');
    let parts: Vec<&str> = simple.split(':').collect();
    let has_value = parts.len() > 2 && parts[2..] != ["*"];
    if has_value || simple.contains(['(', ')', '[', ']', '{', '}', '|', '+', '?', '\\', '.']) {
        return Err(format!("removeAttrs: unsupported pattern: {pattern}"));
    }
    Ok(vec![parts[..parts.len().min(2)].join(":")])
}

/// A property; `null` is the same as leaving it out.
fn get<'a>(object: &'a Object, name: &str) -> Option<&'a Value> {
    object.get(name).filter(|value| !value.is_null())
}

fn check_names(object: &Object, known: &[&str], error: &str) -> Result<(), String> {
    match object.keys().find(|name| !known.contains(&name.as_str())) {
        Some(name) => Err(format!("{error}{name}")),
        None => Ok(()),
    }
}

fn boolean(object: &Object, name: &str) -> Result<Option<bool>, String> {
    let value = get(object, name).map(|value| value.as_bool());
    value.map_or(Ok(None), |value| {
        let value = value.ok_or_else(|| format!("{name} must be a boolean"))?;
        Ok(Some(value))
    })
}

fn string(object: &Object, name: &str) -> Result<Option<String>, String> {
    match get(object, name) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("{name} must be a string")),
    }
}

fn object<'a>(object: &'a Object, name: &str) -> Result<Option<&'a Object>, String> {
    match get(object, name) {
        None => Ok(None),
        Some(Value::Object(value)) => Ok(Some(value)),
        Some(_) => Err(format!("{name} must be an object")),
    }
}

/// An array of strings, or a single one.
fn strings(object: &Object, name: &str) -> Result<Vec<String>, String> {
    let error = || format!("{name} must be an array of strings");
    match get(object, name) {
        None => Ok(Vec::new()),
        Some(Value::String(value)) => Ok(vec![value.clone()]),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| value.as_str().map(str::to_string).ok_or_else(error))
            .collect(),
        Some(_) => Err(error()),
    }
}

fn precision(object: &Object, name: &str) -> Result<Option<usize>, String> {
    let Some(value) = get(object, name) else {
        return Ok(None);
    };
    let number = value
        .as_f64()
        .ok_or_else(|| format!("{name} must be a number"))?;
    if number.fract() != 0.0 || !(0.0..=255.0).contains(&number) {
        return Err(format!("{name} must be an integer between 0 and 255"));
    }
    Ok(Some(number as usize))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize_with_options;

    fn run(config: &str, content: &str) -> String {
        let config = Config::from_json(config).unwrap();
        let svg = format!("<svg>{content}</svg>");
        let output = optimize_with_options(&svg, &config.optimize).unwrap();
        output["<svg>".len()..output.len() - "</svg>".len()].to_string()
    }

    const SHAPES: &str = r#"<title>a</title><g id="b"><rect width="9.1234" height="9"/></g>"#;

    #[test]
    fn test_presets() {
        assert_eq!(run("{}", SHAPES), r#"<path d="M0 0h9.123v9H0z"/>"#);
        assert_eq!(run(r#"{"preset":"default"}"#, SHAPES), run("{}", SHAPES));
        assert_eq!(
            run(r#"{"preset":"safe"}"#, SHAPES),
            r#"<title>a</title><g id="b"><rect height="9" width="9.123"/></g>"#
        );
        assert_eq!(
            run(r#"{"preset":"aggressive"}"#, SHAPES),
            r#"<path d="M0 0h9.12v9H0z"/>"#
        );
        // Options on top of a preset.
        assert_eq!(
            run(
                r#"{"preset":"safe","enable":["removeTitle","cleanupIds","collapseGroups"],"precision":0}"#,
                SHAPES
            ),
            r#"<rect height="9" width="9"/>"#
        );
    }

    #[test]
    fn test_all_plugins_in_presets_exist() {
        for name in NOT_SAFE.iter().chain(&AGGRESSIVE) {
            plugin_name(name).unwrap();
        }
    }

    #[test]
    fn test_svgo_config() {
        // Only the plugins in the list.
        assert_eq!(
            run(r#"{"plugins":["removeTitle"]}"#, SHAPES),
            r#"<g id="b"><rect width="9.1234" height="9"/></g>"#
        );
        assert_eq!(run(r#"{"plugins":[]}"#, SHAPES), SHAPES);
        assert_eq!(
            run(
                r#"{
                    "multipass": true,
                    "js2svg": {"pretty": true},
                    "plugins": [
                        {
                            "name": "preset-default",
                            "params": {"overrides": {
                                "removeTitle": false,
                                "cleanupIds": {"preserve": ["b"]},
                                "convertPathData": {"floatPrecision": 1}
                            }}
                        },
                        {"name": "prefixIds", "params": {"prefix": "x", "delim": "-"}},
                        "removeXMLNS"
                    ]
                }"#,
                SHAPES
            ),
            r#"<title>a</title><path d="M0 0h9.1v9H0z" id="x-b"/>"#
        );
        assert_eq!(
            run(
                r#"{"plugins": [
                    {"name": "removeAttrs", "params": {"attrs": ["(fill|stroke)", "g:data-.*"]}},
                    {"name": "addClassesToSVGElement", "params": {"classNames": []}}
                ]}"#,
                r#"<g data-a="1" fill="red"><path data-a="1" stroke="red"/></g>"#
            ),
            r#"<g><path data-a="1"/></g>"#
        );
    }

    #[test]
    fn test_cleanup_ids() {
        let content = r##"<path d="M0 0h9v9z" id="unused"/><path d="M0 0h9v9z" id="logo"/><use href="#logo"/>"##;
        assert_eq!(
            run(r#"{"cleanupIds":{"preservePrefixes":["un"]}}"#, content),
            r##"<path d="M0 0h9v9z" id="unused"/><path d="M0 0h9v9z" id="a"/><use href="#a"/>"##
        );
        assert_eq!(
            run(r#"{"cleanupIds":{"remove":false,"minify":false}}"#, content),
            content
        );
    }

    #[test]
    fn test_errors() {
        for (config, error) in [
            ("[]", "options must be an object"),
            (r#"{"precison":1}"#, "unknown option: precison"),
            (
                r#"{"precision":1.5}"#,
                "precision must be an integer between 0 and 255",
            ),
            (r#"{"pretty":"yes"}"#, "pretty must be a boolean"),
            (
                r#"{"preset":"none"}"#,
                "unknown preset: none (there are safe, default, aggressive)",
            ),
            (r#"{"enable":["a"]}"#, "unknown plugin(s): a"),
            (
                r#"{"enable":["prefixIds"]}"#,
                "prefixIds needs parameters: set the option prefixIds instead",
            ),
            (
                r#"{"plugins":[{"name":"mine"}]}"#,
                "unknown plugin(s): mine",
            ),
            (
                r#"{"plugins":[{"name":"mergePaths","params":{"force":true}}]}"#,
                "mergePaths: unsupported parameter: force",
            ),
            (
                r#"{"plugins":[{"name":"removeAttrs","params":{"attrs":"fill[a-z]"}}]}"#,
                "removeAttrs: unsupported pattern: fill[a-z]",
            ),
            (
                r#"{"plugins":[{"name":"removeAttrs","params":{"attrs":"path:fill:none"}}]}"#,
                "removeAttrs: unsupported pattern: path:fill:none",
            ),
            (
                r#"{"removeAttrs":[1]}"#,
                "removeAttrs must be an array of strings",
            ),
        ] {
            assert_eq!(Config::from_json(config).unwrap_err(), error, "{config}");
        }
        assert!(Config::from_json("{").is_err());
        assert!(Config::from_json(r#"{"precision":null}"#).is_ok());
    }
}
