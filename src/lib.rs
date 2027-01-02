//! An SVG optimizer: it makes SVG files smaller without changing how they look.
//!
//! ```
//! let svg = r##"<svg xmlns="http://www.w3.org/2000/svg">
//!   <!-- a square -->
//!   <rect x="10" y="10" width="20" height="20" fill="#ff0000"/>
//! </svg>"##;
//!
//! assert_eq!(
//!     svgtidy::optimize(svg),
//!     r##"<svg xmlns="http://www.w3.org/2000/svg"><path d="M10 10h20v20H10z" fill="#f00"/></svg>"##
//! );
//! ```
//!
//! With options, and an error if the input is not valid:
//!
//! ```
//! use svgtidy::{optimize_with_options, pipeline::OptimizeOptions};
//!
//! let options = OptimizeOptions {
//!     precision: 1,
//!     disable: ["removeTitle".to_string()].into(),
//!     ..Default::default()
//! };
//! let svg = r#"<svg><title>Dot</title><circle r="1.234"/></svg>"#;
//! let output = optimize_with_options(svg, &options)?;
//! assert_eq!(output, r#"<svg><title>Dot</title><circle r="1.2"/></svg>"#);
//!
//! assert!(optimize_with_options("<svg><g></svg>", &options).is_err());
//! # Ok::<(), String>(())
//! ```
//!
//! Options can also be read from the JSON of a `svgtidy.config.json`:
//!
//! ```
//! use svgtidy::{config::Config, optimize_with_options};
//!
//! let config = Config::from_json(r#"{ "preset": "safe", "prefixIds": "home-" }"#)?;
//! let svg = r#"<svg><g id="logo"><rect width="9" height="9"/></g></svg>"#;
//! assert_eq!(
//!     optimize_with_options(svg, &config.optimize)?,
//!     r#"<svg><g id="home-logo"><rect height="9" width="9"/></g></svg>"#
//! );
//! # Ok::<(), String>(())
//! ```
//!
//! The plugins and what they do are described in
//! [docs/plugins.md](https://github.com/honkinglin/svgtidy/blob/main/docs/plugins.md).

pub mod config;
mod math;
pub mod parser;
mod path;
mod path_simplify;
pub mod pipeline;
pub mod plugins;
pub mod printer;
pub mod tree;
pub mod visitor;

use crate::config::{Config, Overrides};
use crate::pipeline::{
    apply_and_report, apply_default_pipeline, plugin_descriptors, OptimizeOptions,
};
use crate::tree::Document;
use wasm_bindgen::prelude::*;

/// Optimizes an SVG string with the default options.
///
/// If the input cannot be parsed, it is returned unchanged.
pub fn optimize(svg: &str) -> String {
    match optimize_with_options(svg, &OptimizeOptions::default()) {
        Ok(output) => output,
        Err(_) => svg.to_string(),
    }
}

pub fn optimize_with_options(svg: &str, options: &OptimizeOptions) -> Result<String, String> {
    let doc = optimize_to_document(svg, options)?;
    Ok(printer::print(&doc))
}

pub fn optimize_to_document(svg: &str, options: &OptimizeOptions) -> Result<Document, String> {
    let mut doc = parser::parse(svg)?;
    apply_default_pipeline(&mut doc, options);
    Ok(doc)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_OPTIMIZE: &'static str = r#"
export interface OptimizeOptions {
  /**
   * - `safe` keeps all elements, ids, titles and descriptions, for images that scripts or styles
   *   work with.
   * - `default` is what runs without any options.
   * - `aggressive` adds plugins whose output needs a current browser, and rounds to 2 decimals.
   */
  preset?: 'safe' | 'default' | 'aggressive';
  /** Numeric precision (number of decimal places). Defaults to 3. */
  precision?: number;
  /** Plugins to turn on that are off by default (e.g. "removeDimensions"). */
  enable?: string[];
  /** Plugins to turn off (e.g. "removeTitle"). */
  disable?: string[];
  /** Which ids to keep: these, or the ones that start with one of the prefixes. */
  cleanupIds?: CleanupIdsParams;
  /** Put this in front of all ids and class names, to inline several SVGs in one page. */
  prefixIds?: string;
  /**
   * Attributes to remove, as `attribute` or `element:attribute`. `*` stands for any characters,
   * as in `data-*`.
   */
  removeAttrs?: string[];
  /** Remove elements with one of these ids or classes. */
  removeElementsByAttr?: { id?: string | string[]; class?: string | string[] };
  /** Attributes to add to the root element, unless it has them already. */
  addAttributesToSVGElement?: Record<string, string>;
  /** Classes to add to the root element. */
  addClassesToSVGElement?: string[];
  /** Run the plugins until the output stops getting smaller. Defaults to true. */
  multipass?: boolean;
  /** Indent the output instead of writing it on one line. Defaults to false. */
  pretty?: boolean;
  /**
   * Throw if the input is not a valid SVG document, with the reason and its position, instead of
   * returning it unchanged. Defaults to false.
   */
  strict?: boolean;
  /**
   * Plugins as in the configuration of SVGO: only the ones in the list run. Not together with
   * `preset`.
   */
  plugins?: SvgoPlugin[];
  /** SVGO's name for `precision`. */
  floatPrecision?: number;
  /** SVGO's way to set `pretty`. */
  js2svg?: { pretty?: boolean };
}

export interface CleanupIdsParams {
  /** Remove ids that nothing refers to. Defaults to true. */
  remove?: boolean;
  /** Shorten the other ids. Defaults to true. */
  minify?: boolean;
  preserve?: string | string[];
  preservePrefixes?: string | string[];
}

export type SvgoPlugin = string | { name: string; params?: Record<string, any> };

export interface OptimizeResult {
  /** The optimized SVG. */
  data: string;
  /** Size of the input in bytes, as UTF-8. */
  inputSize: number;
  /** Size of `data` in bytes, as UTF-8. */
  outputSize: number;
  /** Names of the plugins that changed something. */
  plugins: string[];
  /** Why the input is returned unchanged, if it is not a valid SVG. */
  error?: string;
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged, unless
 * `strict` is set. Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;

/** Like `optimize`, but also tells what it did. This is slower. */
export function optimizeWithStats(svg: string, options?: OptimizeOptions): OptimizeResult;

export interface PluginInfo {
  name: string;
  enabledByDefault: boolean;
  /** The presets that run it. */
  presets: ('safe' | 'default' | 'aggressive')[];
}

/** All plugins that `enable` and `disable` accept. */
export function plugins(): PluginInfo[];
"#;

/// JavaScript entry point: `optimize(svg, options?)`.
#[wasm_bindgen(js_name = optimize, skip_typescript)]
pub fn optimize_js(svg: &str, options: JsValue) -> Result<String, JsError> {
    let config = config_from_js(&options)?;
    match optimize_to_document(svg, &config.optimize) {
        Ok(doc) => Ok(print_with(&doc, &config)),
        Err(error) if config.strict => Err(invalid_svg(&error)),
        Err(_) => Ok(svg.to_string()),
    }
}

/// JavaScript: `optimizeWithStats(svg, options?)`.
#[wasm_bindgen(js_name = optimizeWithStats, skip_typescript)]
pub fn optimize_with_stats_js(svg: &str, options: JsValue) -> Result<JsValue, JsError> {
    let config = config_from_js(&options)?;
    let mut error = None;
    let (data, plugins) = match parser::parse(svg) {
        Ok(mut doc) => {
            let plugins = apply_and_report(&mut doc, &config.optimize);
            (print_with(&doc, &config), plugins)
        }
        Err(e) if config.strict => return Err(invalid_svg(&e)),
        Err(e) => {
            error = Some(e);
            (svg.to_string(), Vec::new())
        }
    };

    let result = js_sys::Object::new();
    let set = |name: &str, value: JsValue| {
        // Can't fail for a new object.
        let _ = js_sys::Reflect::set(&result, &name.into(), &value);
    };
    set("inputSize", (svg.len() as f64).into());
    set("outputSize", (data.len() as f64).into());
    set("data", data.into());
    let plugins = plugins.into_iter().map(JsValue::from);
    set("plugins", plugins.collect::<js_sys::Array>().into());
    if let Some(error) = error {
        set("error", error.into());
    }
    Ok(result.into())
}

/// JavaScript: `plugins()`.
#[wasm_bindgen(js_name = plugins, skip_typescript)]
pub fn plugins_js() -> js_sys::Array {
    let presets = config::PRESETS.map(|preset| {
        let mut options = OptimizeOptions::default();
        let _ = config::apply_preset(&mut options, preset);
        (preset, options)
    });
    let plugins = plugin_descriptors().iter().map(|plugin| {
        let presets = presets.iter();
        let presets = presets.filter(|(_, options)| pipeline::is_enabled(plugin, options));
        let presets: js_sys::Array = presets.map(|(name, _)| JsValue::from(*name)).collect();
        let object = js_sys::Object::new();
        let enabled = plugin.enabled_by_default;
        let _ = js_sys::Reflect::set(&object, &"name".into(), &plugin.name.into());
        let _ = js_sys::Reflect::set(&object, &"enabledByDefault".into(), &enabled.into());
        let _ = js_sys::Reflect::set(&object, &"presets".into(), &presets);
        object
    });
    plugins.collect()
}

/// For the command in the npm package (npm/cli), not part of the API.
#[wasm_bindgen(js_name = CliConfig, skip_typescript)]
pub struct CliConfig(Config);

#[wasm_bindgen(js_class = CliConfig)]
impl CliConfig {
    /// From the content of a configuration file, if there is one.
    #[wasm_bindgen(constructor, skip_typescript)]
    pub fn new(json: Option<String>) -> Result<CliConfig, JsError> {
        let config = json.map_or(Ok(Config::default()), |json| Config::from_json(&json));
        Ok(Self(config.map_err(|error| JsError::new(&error))?))
    }

    /// Adds the options of the command line, as JSON.
    #[wasm_bindgen(skip_typescript)]
    pub fn apply(&mut self, overrides: &str) -> Result<(), JsError> {
        let overrides = Overrides::from_json(overrides);
        let result = overrides.and_then(|overrides| self.0.apply(&overrides));
        result.map_err(|error| JsError::new(&error))
    }

    #[wasm_bindgen(skip_typescript)]
    pub fn optimize(&self, svg: &str) -> Result<String, JsError> {
        match optimize_to_document(svg, &self.0.optimize) {
            Ok(doc) => Ok(print_with(&doc, &self.0)),
            Err(error) => Err(JsError::new(&error)),
        }
    }
}

fn print_with(doc: &Document, config: &Config) -> String {
    if config.pretty {
        printer::print_pretty(doc)
    } else {
        printer::print(doc)
    }
}

fn invalid_svg(error: &str) -> JsError {
    JsError::new(&format!("svgtidy: invalid SVG: {error}"))
}

/// The options are read as JSON, so that they work the same as in a configuration file.
fn config_from_js(options: &JsValue) -> Result<Config, JsError> {
    if options.is_undefined() || options.is_null() {
        return Ok(Config::default());
    }
    let json = js_sys::JSON::stringify(options).ok();
    let json = json.and_then(|json| JsValue::from(json).as_string());
    let config = match json {
        Some(json) => Config::from_json(&json),
        None => Err("options must be an object".to_string()),
    };
    config.map_err(|error| JsError::new(&format!("svgtidy: {error}")))
}
