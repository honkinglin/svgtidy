use clap::Parser;
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use svgtidy::config::{apply_preset, Config};
use svgtidy::optimize_to_document;
use svgtidy::pipeline::{unknown_plugin_names, OptimizeOptions};
use svgtidy::printer;
use walkdir::WalkDir;

const CONFIG_FILE: &str = "svgtidy.config.json";

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Files, directories (searched for .svg files) or quoted glob patterns; `-` reads from stdin
    #[arg(required = true)]
    input: Vec<String>,

    /// Output file, or directory if there can be several files. Without it, a single file is
    /// written to stdout
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Overwrite the input files
    #[arg(short, long, conflicts_with = "output")]
    in_place: bool,

    /// Write nothing, and exit with code 1 if a file is not optimized yet
    #[arg(long, conflicts_with_all = ["output", "in_place", "dry_run"])]
    check: bool,

    /// Write nothing, only report the sizes
    #[arg(long)]
    dry_run: bool,

    /// Report errors only
    #[arg(short, long)]
    quiet: bool,

    /// Configuration file [default: svgtidy.config.json in this directory or one above]
    #[arg(short, long, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Don't look for a configuration file
    #[arg(long, conflicts_with = "config")]
    no_config: bool,

    /// Set of plugins to start from: safe, default or aggressive
    #[arg(long)]
    preset: Option<String>,

    /// Set numeric precision [default: 3]
    #[arg(short, long)]
    precision: Option<u8>,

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

/// The configuration file with the command line on top.
fn build_config(args: &Args) -> Result<Config, String> {
    let file = match &args.config {
        Some(file) => Some(file.clone()),
        None if args.no_config => None,
        None => find_config(),
    };
    let mut config = match file {
        Some(file) => fs::read_to_string(&file)
            .map_err(|error| error.to_string())
            .and_then(|json| Config::from_json(&json))
            .map_err(|error| format!("{}: {error}", file.display()))?,
        None => Config::default(),
    };

    config.pretty |= args.pretty;
    let options = &mut config.optimize;
    if let Some(preset) = &args.preset {
        // Replaces the plugins that the file turns on and off.
        let defaults = OptimizeOptions::default();
        options.enable = defaults.enable;
        options.disable = defaults.disable;
        apply_preset(options, preset)?;
    }
    if let Some(precision) = args.precision {
        options.precision = precision as usize;
        options.precisions.clear();
    }
    for name in &args.enable {
        options.disable.remove(name);
        options.enable.insert(name.clone());
    }
    options.disable.extend(args.disable.iter().cloned());
    let unknown = unknown_plugin_names(options);
    if !unknown.is_empty() {
        return Err(format!("Unknown plugin(s): {}", unknown.join(", ")));
    }
    add_params(options, args)?;
    Ok(config)
}

/// Looks in the current directory and the ones above it.
fn find_config() -> Option<PathBuf> {
    let current = std::env::current_dir().ok()?;
    let mut files = current.ancestors().map(|dir| dir.join(CONFIG_FILE));
    files.find(|file| file.is_file())
}

fn add_params(options: &mut OptimizeOptions, args: &Args) -> Result<(), String> {
    let params = &mut options.params;
    if let Some(prefix) = &args.prefix_ids {
        params.prefix_ids = Some(prefix.clone());
    }
    params.remove_attrs.extend(args.remove_attrs.clone());
    params.add_classes.extend(args.add_class.clone());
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
        // Instead of the one from the configuration file.
        params.add_attributes.retain(|(other, _)| other != name);
        let attribute = (name.to_string(), value.to_string());
        params.add_attributes.push(attribute);
    }
    params.validate()
}

fn optimize(text: &str, config: &Config) -> Result<String, String> {
    let doc = optimize_to_document(text, &config.optimize)
        .map_err(|error| format!("Parse error: {error}"))?;
    Ok(if config.pretty {
        printer::print_pretty(&doc)
    } else {
        printer::print(&doc)
    })
}

/// An input file, and its path below an output directory.
struct Input {
    path: PathBuf,
    relative: PathBuf,
}

/// Finds all files. The second value is false if there is exactly one, named as such.
fn find_inputs(patterns: &[String]) -> Result<(Vec<Input>, bool), String> {
    let mut inputs = Vec::new();
    let mut may_be_several = patterns.len() > 1;
    for pattern in patterns {
        let path = Path::new(pattern);
        if path.is_dir() {
            may_be_several = true;
            add_directory(path, path, &mut inputs);
        } else if path.exists() || !pattern.contains(['*', '?', '[']) {
            let relative = path.file_name().map(PathBuf::from).unwrap_or_default();
            let path = path.to_path_buf();
            inputs.push(Input { path, relative });
        } else {
            may_be_several = true;
            let base = glob_base(path);
            let matches = glob::glob(pattern).map_err(|e| format!("{pattern}: {e}"))?;
            let before = inputs.len();
            for path in matches.filter_map(Result::ok) {
                if path.is_dir() {
                    continue;
                }
                let relative = path.strip_prefix(&base).unwrap_or(&path).to_path_buf();
                inputs.push(Input { path, relative });
            }
            if inputs.len() == before {
                return Err(format!("No files match {pattern}"));
            }
        }
    }
    inputs.sort_by(|a, b| a.path.cmp(&b.path));
    inputs.dedup_by(|a, b| a.path == b.path);
    Ok((inputs, may_be_several))
}

fn add_directory(directory: &Path, base: &Path, inputs: &mut Vec<Input>) {
    for entry in WalkDir::new(directory).into_iter().filter_map(Result::ok) {
        let path = entry.path();
        let extension = path.extension().unwrap_or_default();
        if entry.file_type().is_file() && extension.eq_ignore_ascii_case("svg") {
            inputs.push(Input {
                path: path.to_path_buf(),
                relative: path.strip_prefix(base).unwrap_or(path).to_path_buf(),
            });
        }
    }
}

/// The directories in front of the first wildcard.
fn glob_base(pattern: &Path) -> PathBuf {
    let has_wildcard = |part: &Component| {
        let part = part.as_os_str().to_string_lossy();
        part.contains(['*', '?', '['])
    };
    pattern
        .components()
        .take_while(|part| !has_wildcard(part))
        .collect()
}

struct Outcome {
    before: usize,
    after: usize,
    changed: bool,
}

/// Optimizes one file and writes the result, if there is somewhere to write it to.
fn process(input: &Input, output: Option<&Path>, config: &Config) -> Result<Outcome, String> {
    let text =
        fs::read_to_string(&input.path).map_err(|error| format!("Could not read it: {error}"))?;
    let result = optimize(&text, config)?;
    // Many editors end files with a line break; that alone is no reason to change a file.
    let changed = text.trim_end() != result.trim_end();
    if let Some(output) = output {
        if changed || output != input.path {
            write(output, &result)?;
        }
    }
    Ok(Outcome {
        before: text.len(),
        after: if changed { result.len() } else { text.len() },
        changed,
    })
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("Could not write {}: {error}", path.display()))
}

fn print_to_stdout(text: &str) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    let line_break = if text.ends_with('\n') { "" } else { "\n" };
    match write!(stdout, "{text}{line_break}") {
        // The reader has seen enough, as in `svgtidy a.svg | head -c 10`.
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(format!("Could not write to stdout: {error}"))
        }
        _ => Ok(()),
    }
}

fn format_sizes(before: usize, after: usize) -> String {
    let percent = if before == 0 {
        0.0
    } else {
        (after as f64 / before as f64 - 1.0) * 100.0
    };
    format!(
        "{} -> {} ({percent:+.1}%)",
        format_size(before),
        format_size(after)
    )
}

fn format_size(bytes: usize) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1048575 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1048576.0),
    }
}

/// Returns whether everything went well.
fn run(args: &Args) -> Result<bool, String> {
    let config = build_config(args)?;

    if args.input.iter().any(|input| input == "-") {
        return run_stdin(args, &config);
    }

    let (inputs, may_be_several) = find_inputs(&args.input)?;
    let writes = !args.check && !args.dry_run;
    if writes && !args.in_place && args.output.is_none() {
        if may_be_several {
            return Err(
                "several files need an output directory (-o <DIR>), or --in-place to overwrite them"
                    .into(),
            );
        }
        let path = &inputs[0].path;
        let text = fs::read_to_string(path)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        let result = optimize(&text, &config).map_err(|e| format!("{}: {e}", path.display()))?;
        print_to_stdout(&result)?;
        return Ok(true);
    }

    let outputs = output_paths(args, &inputs, may_be_several)?;
    let results: Vec<_> = inputs
        .par_iter()
        .zip(&outputs)
        .map(|(input, output)| {
            let output = output.as_deref().filter(|_| writes);
            process(input, output, &config)
        })
        .collect();
    Ok(report(args, &inputs, &results))
}

fn run_stdin(args: &Args, config: &Config) -> Result<bool, String> {
    if args.input.len() > 1 || args.in_place {
        return Err("stdin (-) can't be used with other files or --in-place".into());
    }
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| format!("Could not read stdin: {error}"))?;
    let result = optimize(&text, config).map_err(|error| format!("stdin: {error}"))?;
    let changed = text.trim_end() != result.trim_end();
    if args.check || args.dry_run {
        if !args.quiet {
            println!("stdin: {}", format_sizes(text.len(), result.len()));
        }
        return Ok(!args.check || !changed);
    }
    match &args.output {
        Some(output) => write(output, &result)?,
        None => print_to_stdout(&result)?,
    }
    Ok(true)
}

/// Where to write each file, if anywhere.
fn output_paths(
    args: &Args,
    inputs: &[Input],
    may_be_several: bool,
) -> Result<Vec<Option<PathBuf>>, String> {
    if args.in_place {
        return Ok(inputs.iter().map(|i| Some(i.path.clone())).collect());
    }
    let Some(output) = &args.output else {
        return Ok(vec![None; inputs.len()]);
    };
    if !may_be_several && !output.is_dir() {
        return Ok(vec![Some(output.clone())]);
    }
    let mut sources: HashMap<&Path, &Path> = HashMap::new();
    for input in inputs {
        if let Some(other) = sources.insert(&input.relative, &input.path) {
            return Err(format!(
                "{} and {} would both be written to {}",
                other.display(),
                input.path.display(),
                output.join(&input.relative).display()
            ));
        }
    }
    let paths = inputs.iter().map(|i| Some(output.join(&i.relative)));
    Ok(paths.collect())
}

fn report(args: &Args, inputs: &[Input], results: &[Result<Outcome, String>]) -> bool {
    let (mut before, mut after, mut failed, mut changed) = (0, 0, 0, 0);
    let mut lines = String::new();
    for (input, result) in inputs.iter().zip(results) {
        let path = input.path.display();
        match result {
            Ok(outcome) => {
                before += outcome.before;
                after += outcome.after;
                changed += usize::from(outcome.changed);
                // For --check only the files to look at.
                if outcome.changed || !args.check {
                    let sizes = format_sizes(outcome.before, outcome.after);
                    lines += &format!("{path}: {sizes}\n");
                }
            }
            Err(error) => {
                failed += 1;
                eprintln!("Error: {path}: {error}");
            }
        }
    }

    if !args.quiet {
        let files = |n: usize| format!("{n} file{}", if n == 1 { "" } else { "s" });
        let mut summary = if args.check {
            format!("{} checked, {changed} not optimized", files(results.len()))
        } else {
            let sizes = format_sizes(before, after);
            let done = if args.dry_run { " (dry run)" } else { "" };
            format!("{}{done}: {sizes}", files(results.len() - failed))
        };
        if failed > 0 {
            summary += &format!(", {failed} failed");
        }
        // One file has said it all, unless something is to be explained.
        if results.len() != 1 || args.check || args.dry_run {
            lines += &summary;
        }
        if !lines.is_empty() {
            let _ = print_to_stdout(&lines);
        }
    }
    failed == 0 && (!args.check || changed == 0)
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
