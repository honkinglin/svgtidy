pub mod parser;
pub mod pipeline;
pub mod plugins;
pub mod printer;
pub mod tree;
pub mod visitor;

use crate::pipeline::{apply_default_pipeline, unknown_plugin_names, OptimizeOptions};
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
  /** Numeric precision (number of decimal places). Defaults to 3. */
  precision?: number;
  /** Plugins to turn on, including ones that are off by default (e.g. "mergePaths"). */
  enable?: string[];
  /** Plugins to turn off (e.g. "removeTitle"). */
  disable?: string[];
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged.
 * Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;
"#;

/// JavaScript entry point: `optimize(svg, options?)`.
#[wasm_bindgen(js_name = optimize, skip_typescript)]
pub fn optimize_js(svg: &str, options: JsValue) -> Result<String, JsError> {
    let options = options_from_js(&options).map_err(|e| JsError::new(&e))?;
    Ok(optimize_with_options(svg, &options).unwrap_or_else(|_| svg.to_string()))
}

fn options_from_js(value: &JsValue) -> Result<OptimizeOptions, String> {
    let mut options = OptimizeOptions::default();
    if value.is_undefined() || value.is_null() {
        return Ok(options);
    }
    if !value.is_object() {
        return Err("svgtidy: options must be an object".to_string());
    }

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

    let unknown = unknown_plugin_names(&options);
    if !unknown.is_empty() {
        return Err(format!(
            "svgtidy: unknown plugin(s): {}",
            unknown.join(", ")
        ));
    }
    Ok(options)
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
