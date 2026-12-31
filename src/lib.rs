pub mod parser;
mod path;
mod path_simplify;
pub mod pipeline;
pub mod plugins;
pub mod printer;
pub mod tree;
pub mod visitor;

use crate::pipeline::{apply_default_pipeline, unknown_plugin_names, OptimizeOptions};
use crate::plugins::PluginParams;
use crate::tree::Document;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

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
  /** Numeric precision (number of decimal places). Defaults to 3. */
  precision?: number;
  /** Plugins to turn on that are off by default (e.g. "removeDimensions"). */
  enable?: string[];
  /** Plugins to turn off (e.g. "removeTitle"). */
  disable?: string[];
  /** Put this in front of all ids and class names, to inline several SVGs in one page. */
  prefixIds?: string;
  /**
   * Attributes to remove, as `attribute` or `element:attribute`. `*` stands for any characters,
   * as in `data-*`.
   */
  removeAttrs?: string[];
  /** Remove elements with one of these ids or classes. */
  removeElementsByAttr?: { id?: string[]; class?: string[] };
  /** Attributes to add to the root element, unless it has them already. */
  addAttributesToSVGElement?: Record<string, string>;
  /** Classes to add to the root element. */
  addClassesToSVGElement?: string[];
  /** Indent the output instead of writing it on one line. Defaults to false. */
  pretty?: boolean;
  /**
   * Throw if the input is not a valid SVG document, with the reason and its position, instead of
   * returning it unchanged. Defaults to false.
   */
  strict?: boolean;
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged, unless
 * `strict` is set. Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;
"#;

/// JavaScript entry point: `optimize(svg, options?)`.
#[wasm_bindgen(js_name = optimize, skip_typescript)]
pub fn optimize_js(svg: &str, options: JsValue) -> Result<String, JsError> {
    let options = options_from_js(&options).map_err(|e| JsError::new(&e))?;
    match optimize_to_document(svg, &options.optimize) {
        Ok(doc) if options.pretty => Ok(printer::print_pretty(&doc)),
        Ok(doc) => Ok(printer::print(&doc)),
        Err(error) if options.strict => {
            Err(JsError::new(&format!("svgtidy: invalid SVG: {error}")))
        }
        Err(_) => Ok(svg.to_string()),
    }
}

#[derive(Default)]
struct JsOptions {
    optimize: OptimizeOptions,
    pretty: bool,
    strict: bool,
}

const JS_OPTION_NAMES: [&str; 10] = [
    "precision",
    "enable",
    "disable",
    "prefixIds",
    "removeAttrs",
    "removeElementsByAttr",
    "addAttributesToSVGElement",
    "addClassesToSVGElement",
    "pretty",
    "strict",
];

fn options_from_js(value: &JsValue) -> Result<JsOptions, String> {
    let mut js_options = JsOptions::default();
    if value.is_undefined() || value.is_null() {
        return Ok(js_options);
    }
    let Some(object) = value.dyn_ref::<js_sys::Object>() else {
        return Err("svgtidy: options must be an object".to_string());
    };
    for name in js_sys::Object::keys(object).iter() {
        let name = String::from(js_sys::JsString::from(name));
        if !JS_OPTION_NAMES.contains(&name.as_str()) {
            return Err(format!("svgtidy: unknown option: {name}"));
        }
    }

    js_options.pretty = boolean(value, "pretty")?;
    js_options.strict = boolean(value, "strict")?;
    let options = &mut js_options.optimize;

    let precision = get_property(value, "precision")?;
    if !precision.is_undefined() && !precision.is_null() {
        let n = precision
            .as_f64()
            .ok_or("svgtidy: options.precision must be a number")?;
        if n.fract() != 0.0 || !(0.0..=255.0).contains(&n) {
            return Err("svgtidy: options.precision must be an integer between 0 and 255".into());
        }
        options.precision = n as usize;
    }

    options.enable = string_list(value, "enable")?.into_iter().collect();
    options.disable = string_list(value, "disable")?.into_iter().collect();

    options.params = params_from_js(value)?;
    let checked = options.params.validate();
    checked.map_err(|error| format!("svgtidy: options.{error}"))?;

    let unknown = unknown_plugin_names(options);
    if !unknown.is_empty() {
        return Err(format!(
            "svgtidy: unknown plugin(s): {}",
            unknown.join(", ")
        ));
    }
    Ok(js_options)
}

fn params_from_js(value: &JsValue) -> Result<PluginParams, String> {
    let mut params = PluginParams {
        remove_attrs: string_list(value, "removeAttrs")?,
        add_classes: string_list(value, "addClassesToSVGElement")?,
        ..Default::default()
    };

    let prefix = get_property(value, "prefixIds")?;
    if !prefix.is_undefined() && !prefix.is_null() {
        let prefix = prefix.as_string();
        params.prefix_ids = Some(prefix.ok_or("svgtidy: options.prefixIds must be a string")?);
    }

    if let Some(remove) = object(value, "removeElementsByAttr")? {
        for name in js_sys::Object::keys(&remove).iter() {
            let name = name.as_string().unwrap_or_default();
            if name != "id" && name != "class" {
                return Err(format!(
                    "svgtidy: options.removeElementsByAttr only supports id and class, not {name}"
                ));
            }
        }
        params.remove_ids = string_list(&remove, "id")?;
        params.remove_classes = string_list(&remove, "class")?;
    }

    if let Some(attributes) = object(value, "addAttributesToSVGElement")? {
        for name in js_sys::Object::keys(&attributes).iter() {
            let name = name.as_string().unwrap_or_default();
            let value = get_property(&attributes, &name)?
                .as_string()
                .ok_or_else(|| {
                    format!("svgtidy: options.addAttributesToSVGElement.{name} must be a string")
                })?;
            params.add_attributes.push((name, value));
        }
    }
    Ok(params)
}

fn object(value: &JsValue, key: &str) -> Result<Option<js_sys::Object>, String> {
    let property = get_property(value, key)?;
    if property.is_undefined() || property.is_null() {
        return Ok(None);
    }
    let object = property.dyn_into::<js_sys::Object>();
    object
        .map(Some)
        .map_err(|_| format!("svgtidy: options.{key} must be an object"))
}

fn boolean(value: &JsValue, key: &str) -> Result<bool, String> {
    let property = get_property(value, key)?;
    if property.is_undefined() || property.is_null() {
        return Ok(false);
    }
    property
        .as_bool()
        .ok_or_else(|| format!("svgtidy: options.{} must be a boolean", key))
}

fn get_property(value: &JsValue, key: &str) -> Result<JsValue, String> {
    js_sys::Reflect::get(value, &JsValue::from_str(key))
        .map_err(|_| format!("svgtidy: could not read options.{}", key))
}

fn string_list(value: &JsValue, key: &str) -> Result<Vec<String>, String> {
    let list = get_property(value, key)?;
    if list.is_undefined() || list.is_null() {
        return Ok(Vec::new());
    }
    if !js_sys::Array::is_array(&list) {
        return Err(format!(
            "svgtidy: options.{} must be an array of strings",
            key
        ));
    }
    js_sys::Array::from(&list)
        .iter()
        .map(|item| {
            item.as_string()
                .ok_or_else(|| format!("svgtidy: options.{} must be an array of strings", key))
        })
        .collect()
}
