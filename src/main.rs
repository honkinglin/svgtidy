use clap::Parser;
use rayon::prelude::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use svgtidy::optimize_to_document;
use svgtidy::pipeline::{unknown_plugin_names, OptimizeOptions};
use svgtidy::plugins::PluginParams;
use svgtidy::printer;
use walkdir::WalkDir;

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Input file or directory
    input: PathBuf,

    /// Output file or directory (optional)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Set numeric precision
    #[arg(short, long, default_value_t = 3)]
    precision: u8,

    /// Enable specific plugins (comma-separated list)
    #[arg(long, value_delimiter = ',')]
    enable: Vec<String>,

    /// Disable specific plugins (comma-separated list)
    #[arg(long, value_delimiter = ',')]
    disable: Vec<String>,

    /// Put this in front of all ids and class names (prefixIds)
    #[arg(long, value_name = "PREFIX")]
    prefix_ids: Option<String>,

    /// Remove attributes, as `attribute` or `element:attribute` with `*` as a wildcard
    /// (comma-separated list, removeAttrs)
    #[arg(long, value_delimiter = ',', value_name = "PATTERN")]
    remove_attrs: Vec<String>,

    /// Remove elements by `#id` or `.class` (comma-separated list, removeElementsByAttr)
    #[arg(long, value_delimiter = ',', value_name = "SELECTOR")]
    remove_elements: Vec<String>,

    /// Add an attribute to the root element, can be repeated (addAttributesToSVGElement)
    #[arg(long, value_name = "NAME=VALUE")]
    add_attribute: Vec<String>,

    /// Add classes to the root element (comma-separated list, addClassesToSVGElement)
    #[arg(long, value_delimiter = ',', value_name = "CLASS")]
    add_class: Vec<String>,

    /// Pretty print output (disable minification)
    #[arg(long)]
    pretty: bool,
}

fn build_params(args: &Args) -> Result<PluginParams, String> {
    let mut params = PluginParams {
        prefix_ids: args.prefix_ids.clone(),
        remove_attrs: args.remove_attrs.clone(),
        add_classes: args.add_class.clone(),
        ..Default::default()
    };
    for selector in &args.remove_elements {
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
    for attribute in &args.add_attribute {
        let (name, value) = attribute
            .split_once('=')
            .ok_or_else(|| format!("--add-attribute needs NAME=VALUE, not {attribute:?}"))?;
        let attribute = (name.to_string(), value.to_string());
        params.add_attributes.push(attribute);
    }
    params.validate()?;
    Ok(params)
}

fn build_options(args: &Args) -> Result<OptimizeOptions, String> {
    let options = OptimizeOptions {
        precision: args.precision as usize,
        enable: args.enable.iter().cloned().collect(),
        disable: args.disable.iter().cloned().collect(),
        params: build_params(args)?,
    };

    let unknown = unknown_plugin_names(&options);
    if unknown.is_empty() {
        Ok(options)
    } else {
        Err(format!("Unknown plugin(s): {}", unknown.join(", ")))
    }
}

fn process_string(text: &str, options: &OptimizeOptions, pretty: bool) -> Result<String, String> {
    let doc = optimize_to_document(text, options).map_err(|e| format!("Parse error: {}", e))?;
    if pretty {
        Ok(printer::print_pretty(&doc))
    } else {
        Ok(printer::print(&doc))
    }
}

fn main() {
    let args = Args::parse();
    let options = match build_options(&args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("Error: {}", error);
            std::process::exit(1);
        }
    };

    if args.input.is_dir() {
        // Batch Mode: an output directory is required so files are never silently dropped
        // or overwritten in place.
        let out_dir = match args.output {
            Some(ref dir) => dir.clone(),
            None => {
                eprintln!(
                    "Error: an output directory is required when the input is a directory (use -o <DIR>)"
                );
                std::process::exit(1);
            }
        };

        let files: Vec<PathBuf> = WalkDir::new(&args.input)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "svg"))
            .map(|e| e.path().to_owned())
            .collect();

        println!("Found {} SVG files. Processing in parallel...", files.len());

        let failures = AtomicUsize::new(0);
        files.par_iter().for_each(|input_path| {
            // Mirror structure: out_dir + (input_path - args.input)
            let relative = input_path
                .strip_prefix(&args.input)
                .unwrap_or(input_path.as_path());
            let output_path = out_dir.join(relative);

            let result = fs::read_to_string(input_path)
                .map_err(|e| format!("Could not read file: {}", e))
                .and_then(|text| process_string(&text, &options, args.pretty))
                .and_then(|out| {
                    if let Some(parent) = output_path.parent() {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("Could not create {:?}: {}", parent, e))?;
                    }
                    fs::write(&output_path, out)
                        .map_err(|e| format!("Could not write {:?}: {}", output_path, e))
                });

            if let Err(e) = result {
                failures.fetch_add(1, Ordering::Relaxed);
                eprintln!("Error processing {:?}: {}", input_path, e);
            }
        });

        let failed = failures.into_inner();
        println!(
            "Done. {} optimized, {} failed.",
            files.len() - failed,
            failed
        );
        if failed > 0 {
            std::process::exit(1);
        }
    } else {
        // Single File Mode
        match fs::read_to_string(&args.input) {
            Ok(text) => match process_string(&text, &options, args.pretty) {
                Ok(out) => {
                    if let Some(output_path) = args.output {
                        if let Err(e) = fs::write(&output_path, out) {
                            eprintln!("Could not write {:?}: {}", output_path, e);
                            std::process::exit(1);
                        }
                    } else {
                        println!("{}", out);
                    }
                }
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("Could not read input file: {}", e);
                std::process::exit(1);
            }
        }
    }
}
