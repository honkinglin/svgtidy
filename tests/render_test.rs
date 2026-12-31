//! Renders every corpus file with resvg before and after optimizing and compares the pixels.
//!
//! To check other SVGs too, point `SVGTIDY_CORPUS` at one or more directories (separated like
//! `PATH`) and use a release build:
//!
//! ```sh
//! SVGTIDY_CORPUS=~/icons cargo test --release --test render_test
//! ```
//!
//! `SVGTIDY_ENABLE` can list plugins to turn on, separated by commas.
//!
//! Text is rendered with the fonts in `tests/fonts`; they only have the characters that the corpus
//! needs. `SVGTIDY_FONTS` can name a directory with more.

use rayon::prelude::*;
use resvg::{tiny_skia, usvg};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use svgtidy::pipeline::{plugin_descriptors, OptimizeOptions};
use svgtidy::printer::print_pretty;
use svgtidy::{optimize_to_document, optimize_with_options};

/// The longer side of the rendered images, in pixels.
const RENDER_SIZE: f32 = 256.0;
/// A pixel counts as different when a color channel changes by more than this (of 255). Rounding
/// coordinates moves edges by a fraction of a pixel, which only changes antialiasing slightly.
const CHANNEL_TOLERANCE: u8 = 32;
/// The share of pixels that may be different.
const MAX_DIFFERENT: f64 = 0.0002;
/// The same for the files in `known-differences.txt`.
const MAX_KNOWN_DIFFERENT: f64 = 0.0005;
const KNOWN_DIFFERENCES: &str = include_str!("known-differences.txt");

enum Outcome {
    Same,
    /// resvg cannot render the original, so there is nothing to compare with.
    NotRenderable,
}

#[test]
fn optimizing_does_not_change_rendering() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![root.join("test-cases"), root.join("tests/corpus")];
    if let Some(extra) = std::env::var_os("SVGTIDY_CORPUS") {
        dirs.extend(std::env::split_paths(&extra));
    }

    let mut files: Vec<PathBuf> = dirs
        .iter()
        .flat_map(|dir| walkdir::WalkDir::new(dir).sort_by_file_name())
        .map(|entry| entry.expect("cannot read the corpus").into_path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    files.dedup();
    assert!(!files.is_empty(), "no SVG files found in {dirs:?}");

    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_fonts_dir(root.join("tests/fonts"));
    if let Some(dir) = std::env::var_os("SVGTIDY_FONTS") {
        fonts.load_fonts_dir(dir);
    }
    let family = fonts.faces().next().map(|face| face.families[0].0.clone());
    if let Some(family) = family {
        // Text without a known font-family falls back to these.
        fonts.set_serif_family(family.clone());
        fonts.set_sans_serif_family(family);
    }
    let fonts = usvg::FontdbResolver::new(move || fonts);

    let results: Vec<_> = files
        .par_iter()
        .map(|path| (path, check(path, &fonts)))
        .collect();

    let skipped = results
        .iter()
        .filter(|(_, result)| matches!(result, Ok(Outcome::NotRenderable)))
        .count();
    let failures: Vec<String> = results
        .iter()
        .filter_map(|(path, result)| match result {
            Err(error) => Some(format!("{}: {error}", path.display())),
            Ok(_) => None,
        })
        .collect();

    println!(
        "{} files, {skipped} not renderable, {} failed",
        files.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The list has the ends of paths, one in each line.
fn max_different(path: &Path) -> f64 {
    let mut known = KNOWN_DIFFERENCES
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    if known.any(|end| path.ends_with(end)) {
        MAX_KNOWN_DIFFERENT
    } else {
        MAX_DIFFERENT
    }
}

fn check(path: &Path, fonts: &usvg::FontdbResolver) -> Result<Outcome, String> {
    let Ok(input) = std::fs::read_to_string(path) else {
        return Ok(Outcome::NotRenderable); // not UTF-8
    };
    let max_different = max_different(path);
    let options = usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        ..Default::default()
    };
    let resolvers = usvg::Resolvers {
        font: fonts,
        ..Default::default()
    };
    // resvg may also panic on unusual files.
    let original = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let tree = usvg::Tree::from_str(&input, &options, &resolvers).ok()?;
        let image = render(&tree, 1);
        Some((tree, image))
    }));
    let Ok(Some((before, image))) = original else {
        return Ok(Outcome::NotRenderable);
    };

    let compare = |svgtidy_options: &OptimizeOptions| -> Result<(), String> {
        let optimize = |svg: &str| {
            std::panic::catch_unwind(|| optimize_with_options(svg, svgtidy_options))
                .map_err(|_| "panicked".to_string())?
        };
        let output = optimize(&input)?;
        let after = usvg::Tree::from_str(&output, &options, &resolvers)
            .map_err(|error| format!("the output is not a valid SVG: {error}"))?;
        let (old, new) = (before.size(), after.size());
        // They are rounded to 3 decimals, too.
        let is_same = |a: f32, b: f32| (a - b).abs() <= 0.001;
        if !is_same(old.width(), new.width()) || !is_same(old.height(), new.height()) {
            return Err(format!(
                "the size changed from {}x{} to {}x{}",
                old.width(),
                old.height(),
                new.width(),
                new.height()
            ));
        }
        let mut different = different_pixels(&image, &render(&after, 1));
        if different > max_different {
            // resvg samples each pixel row at four heights only, so moving a long edge by a
            // hair can change a whole row. Look again with more samples.
            different = different_pixels(&render(&before, 4), &render(&after, 4));
        }
        if different > max_different {
            return Err(format!("{:.3}% of the pixels changed", different * 100.0));
        }
        // Indentation must not show up in text.
        if output.contains("<text") {
            let doc = optimize_to_document(&input, svgtidy_options)?;
            let pretty = usvg::Tree::from_str(&print_pretty(&doc), &options, &resolvers)
                .map_err(|error| format!("the pretty output is not a valid SVG: {error}"))?;
            if different_pixels(&render(&after, 1), &render(&pretty, 1)) > 0.0 {
                return Err("the pretty output looks different".into());
            }
        }
        if optimize(&output)? != output {
            return Err("optimizing twice gives a different result".into());
        }
        Ok(())
    };

    compare(&base_options()).map_err(|error| {
        // Name the plugins to look at: those without which the file passes.
        let culprits: Vec<&str> = plugin_descriptors()
            .iter()
            .filter(|plugin| plugin.enabled_by_default)
            .map(|plugin| plugin.name)
            .filter(|name| {
                let mut options = base_options();
                options.disable.insert(name.to_string());
                compare(&options).is_ok()
            })
            .collect();
        format!("{error} (passes without: {})", culprits.join(", "))
    })?;
    Ok(Outcome::Same)
}

/// Renders at `RENDER_SIZE`, averaging `oversample`² pixels into one.
fn render(tree: &usvg::Tree, oversample: u32) -> Vec<[u8; 4]> {
    let size = tree.size();
    let scale = RENDER_SIZE / size.width().max(size.height());
    let pixels = |length: f32| (length * scale).ceil().max(1.0) as u32;
    let (width, height) = (pixels(size.width()), pixels(size.height()));

    let mut pixmap = tiny_skia::Pixmap::new(width * oversample, height * oversample).unwrap();
    let scale = scale * oversample as f32;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(tree, transform, &mut pixmap.as_mut());

    let mut sums = vec![[0u32; 4]; (width * height) as usize];
    for (i, pixel) in pixmap.data().chunks_exact(4).enumerate() {
        let x = i as u32 % (width * oversample) / oversample;
        let y = i as u32 / (width * oversample) / oversample;
        for (sum, channel) in sums[(y * width + x) as usize].iter_mut().zip(pixel) {
            *sum += u32::from(*channel);
        }
    }
    sums.iter()
        .map(|sum| sum.map(|channel| (channel / (oversample * oversample)) as u8))
        .collect()
}

fn different_pixels(a: &[[u8; 4]], b: &[[u8; 4]]) -> f64 {
    let is_different = |(a, b): &(&[u8; 4], &[u8; 4])| {
        a.iter()
            .zip(b.iter())
            .any(|(a, b)| a.abs_diff(*b) > CHANNEL_TOLERANCE)
    };
    a.iter().zip(b).filter(is_different).count() as f64 / a.len() as f64
}

fn base_options() -> OptimizeOptions {
    let enable = std::env::var("SVGTIDY_ENABLE").unwrap_or_default();
    OptimizeOptions {
        enable: enable
            .split(',')
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect(),
        ..Default::default()
    }
}
