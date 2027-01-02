use crate::plugins::util::{
    selectors_depend_on_attributes, selectors_depend_on_siblings, stylesheet_selectors,
};
use crate::plugins::{
    CleanupAttrs, CleanupEnableBackground, CleanupListOfValues, CleanupNumericValues,
    CollapseGroups, ConvertColors, ConvertEllipseToCircle, ConvertOneStopGradients,
    ConvertPathData, ConvertShapeToPath, ConvertStyleToAttrs, ConvertTransform, InlineStyles,
    MergePaths, MergeStyles, MinifyStyles, MoveElemsAttrsToGroup, MoveGroupAttrsToElems, Plugin,
    PluginParams, RemoveComments, RemoveDeprecatedAttrs, RemoveDesc, RemoveDimensions,
    RemoveDoctype, RemoveEditorsNSData, RemoveEmptyAttrs, RemoveEmptyContainers, RemoveEmptyText,
    RemoveHiddenElems, RemoveMetadata, RemoveNonInheritableGroupAttrs, RemoveOffCanvasPaths,
    RemoveRasterImages, RemoveScriptElement, RemoveStyleElement, RemoveTitle,
    RemoveUnknownsAndDefaults, RemoveUnusedNS, RemoveUselessDefs, RemoveUselessStrokeAndFill,
    RemoveViewBox, RemoveXMLNS, RemoveXMLProcInst, RemoveXlink, ReusePaths, SortAttrs,
    SortDefsChildren,
};
use crate::printer;
use crate::tree::Document;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct OptimizeOptions {
    /// Number of decimals.
    pub precision: usize,
    /// Another number of decimals for some plugins.
    pub precisions: HashMap<String, usize>,
    /// Plugins to turn on that are off by default.
    pub enable: HashSet<String>,
    /// Plugins to turn off. This wins over `enable`.
    pub disable: HashSet<String>,
    pub params: PluginParams,
    /// Run the plugins until the output stops getting smaller, not only once.
    pub multipass: bool,
}

impl Default for OptimizeOptions {
    fn default() -> Self {
        Self {
            precision: 3,
            precisions: HashMap::new(),
            enable: HashSet::new(),
            disable: HashSet::new(),
            params: PluginParams::default(),
            multipass: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PluginDescriptor {
    pub name: &'static str,
    pub enabled_by_default: bool,
}

/// All plugins, in the order they run.
const PLUGIN_DESCRIPTORS: &[PluginDescriptor] = &[
    PluginDescriptor {
        name: "removeDoctype",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeXMLProcInst",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeComments",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeMetadata",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeTitle",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeDesc",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeEditorsNSData",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeScriptElement",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeRasterImages",
        // Embedded images are visible content; removing them is opt-in, as in SVGO.
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "removeStyleElement",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "mergeStyles",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "minifyStyles",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "inlineStyles",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertStyleToAttrs",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "cleanupAttrs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "cleanupEnableBackground",
        enabled_by_default: true,
    },
    // The next ones are opt-in: they need SVG 2, HTML around the image or a fixed size.
    PluginDescriptor {
        name: "removeXlink",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "removeViewBox",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "removeXMLNS",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "removeDeprecatedAttrs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeDimensions",
        // Without width and height the image no longer has a size of its own.
        enabled_by_default: false,
    },
    // Normalize values first: the plugins below compare them.
    PluginDescriptor {
        name: "removeEmptyAttrs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertColors",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "cleanupNumericValues",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "cleanupListOfValues",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeUselessStrokeAndFill",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertOneStopGradients",
        enabled_by_default: true,
    },
    // Then remove elements and ids, which lets more groups collapse.
    PluginDescriptor {
        name: "removeHiddenElems",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeEmptyText",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeUselessDefs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeEmptyContainers",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "cleanupIds",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeNonInheritableGroupAttrs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeUnknownsAndDefaults",
        enabled_by_default: true,
    },
    // From here to collapseGroups: see GROUP_PLUGINS.
    PluginDescriptor {
        name: "convertTransform",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "moveElemsAttrsToGroup",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "moveGroupAttrsToElems",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "collapseGroups",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertEllipseToCircle",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertShapeToPath",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "reusePaths",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "mergePaths",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "convertPathData",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "removeOffCanvasPaths",
        enabled_by_default: false,
    },
    PluginDescriptor {
        name: "removeUnusedNS",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "sortAttrs",
        enabled_by_default: true,
    },
    PluginDescriptor {
        name: "sortDefsChildren",
        enabled_by_default: true,
    },
];

pub fn plugin_descriptors() -> &'static [PluginDescriptor] {
    PLUGIN_DESCRIPTORS
}

/// Runs all plugins, again and again until the output does not get shorter anymore: what one plugin
/// does can make room for one that ran before it.
pub fn apply_default_pipeline(doc: &mut Document, options: &OptimizeOptions) {
    run(doc, options, &mut None);
}

/// Like `apply_default_pipeline`. Returns the names of the plugins that changed something.
pub fn apply_and_report(doc: &mut Document, options: &OptimizeOptions) -> Vec<&'static str> {
    let mut changed = Some(HashSet::new());
    run(doc, options, &mut changed);
    let changed = changed.unwrap_or_default();
    let names = plugin_descriptors().iter().map(|plugin| plugin.name);
    names.filter(|name| changed.contains(name)).collect()
}

/// Collects the names of plugins that changed something, if that is asked for: finding out takes
/// a copy of the document for each plugin.
type Changed = Option<HashSet<&'static str>>;

fn run(doc: &mut Document, options: &OptimizeOptions, changed: &mut Changed) {
    options.params.apply_before(doc);
    run_until_stable(doc, options, changed);
    options.params.apply_after(doc);
}

fn run_until_stable(doc: &mut Document, options: &OptimizeOptions, changed: &mut Changed) {
    run_plugins(doc, options, changed);
    if !options.multipass {
        return;
    }
    let mut length = printer::print(doc).len();
    for _ in 1..MAX_PASSES {
        let before = doc.root.clone();
        run_plugins(doc, options, changed);
        if doc.root == before {
            break;
        }
        let new_length = printer::print(doc).len();
        if new_length > length {
            doc.root = before;
            break;
        }
        length = new_length;
    }
}

const MAX_PASSES: usize = 10;

type ActivePlugin = (usize, Box<dyn Plugin>);

fn apply_all(plugins: &[ActivePlugin], doc: &mut Document, changed: &mut Changed) {
    for (index, plugin) in plugins {
        let before = changed.is_some().then(|| doc.root.clone());
        plugin.apply(doc);
        if let (Some(changed), Some(before)) = (changed.as_mut(), before) {
            if before != doc.root {
                changed.insert(plugin_descriptors()[*index].name);
            }
        }
    }
}

fn run_plugins(doc: &mut Document, options: &OptimizeOptions, changed: &mut Changed) {
    let features = document_features(doc);
    let plugins = resolve_plugins(options, &features);
    let (first, last) = GROUP_PLUGINS;
    let start = plugins.partition_point(|(index, _)| *index < plugin_index(first));
    let end = plugins.partition_point(|(index, _)| *index <= plugin_index(last));

    apply_all(&plugins[..start], doc, changed);
    for _ in 0..MAX_GROUP_PASSES {
        let before = features.has_group.then(|| doc.root.clone());
        apply_all(&plugins[start..end], doc, changed);
        if before.is_none_or(|before| before == doc.root) {
            break;
        }
    }
    apply_all(&plugins[end..], doc, changed);
}

/// The first and the last of the plugins that restructure groups. Collapsing one group can make
/// another one collapsible, so these run until nothing changes.
const GROUP_PLUGINS: (&str, &str) = ("convertTransform", "collapseGroups");
const MAX_GROUP_PASSES: usize = 10;

fn plugin_index(name: &str) -> usize {
    plugin_descriptors()
        .iter()
        .position(|plugin| plugin.name == name)
        .expect("the plugin is in the list")
}

pub fn unknown_plugin_names(options: &OptimizeOptions) -> Vec<String> {
    let known: HashSet<&str> = plugin_descriptors()
        .iter()
        .map(|plugin| plugin.name)
        .collect();
    let mut unknown: Vec<String> = options
        .enable
        .iter()
        .chain(options.disable.iter())
        .filter(|name| !known.contains(name.as_str()))
        .cloned()
        .collect();
    unknown.sort();
    unknown.dedup();
    unknown
}

fn resolve_plugins(options: &OptimizeOptions, features: &DocumentFeatures) -> Vec<ActivePlugin> {
    plugin_descriptors()
        .iter()
        .enumerate()
        .filter(|(_, descriptor)| is_enabled(descriptor, options))
        .filter(|(_, descriptor)| should_run_plugin(descriptor.name, features))
        .map(|(index, descriptor)| (index, build_plugin(descriptor.name, options)))
        .collect()
}

#[derive(Default)]
struct DocumentFeatures {
    has_group: bool,
    has_style_element: bool,
    has_style_attr: bool,
    has_enable_background: bool,
    /// A stylesheet selects elements by their position among their siblings.
    selects_by_position: bool,
    /// A stylesheet selects elements by presentation attributes.
    selects_by_attribute: bool,
}

fn document_features(doc: &Document) -> DocumentFeatures {
    let mut features = DocumentFeatures::default();
    collect_document_features(&doc.root, &mut features);
    if features.has_style_element {
        let selectors = stylesheet_selectors(&doc.root);
        features.selects_by_position = selectors_depend_on_siblings(&selectors);
        features.selects_by_attribute = selectors_depend_on_attributes(&selectors);
    }
    features
}

fn collect_document_features(nodes: &[crate::tree::Node], features: &mut DocumentFeatures) {
    for node in nodes {
        if let crate::tree::Node::Element(elem) = node {
            if elem.name == "g" {
                features.has_group = true;
            }
            if elem.local_name() == "style" {
                features.has_style_element = true;
            }
            if elem.attributes.contains_key("style") {
                features.has_style_attr = true;
            }
            if elem.attributes.contains_key("enable-background") {
                features.has_enable_background = true;
            }
            collect_document_features(&elem.children, features);
        }
    }
}

fn should_run_plugin(name: &str, features: &DocumentFeatures) -> bool {
    // These remove or reorder elements, so others would change their position.
    let changes_positions = matches!(
        name,
        "removeTitle"
            | "removeDesc"
            | "removeMetadata"
            | "removeEditorsNSData"
            | "mergeStyles"
            | "removeHiddenElems"
            | "removeEmptyText"
            | "removeUselessDefs"
            | "removeEmptyContainers"
            | "convertOneStopGradients"
            | "mergePaths"
            | "removeOffCanvasPaths"
            | "sortDefsChildren"
    );
    if changes_positions && features.selects_by_position {
        return false;
    }

    let changes_attributes = matches!(
        name,
        "cleanupAttrs"
            | "cleanupEnableBackground"
            | "cleanupListOfValues"
            | "cleanupNumericValues"
            | "convertColors"
            | "convertOneStopGradients"
            | "convertPathData"
            | "convertStyleToAttrs"
            | "convertTransform"
            | "inlineStyles"
            | "minifyStyles"
            | "removeDimensions"
            | "removeEmptyAttrs"
            | "removeNonInheritableGroupAttrs"
            | "removeUnknownsAndDefaults"
            | "removeViewBox"
    );
    if changes_attributes && features.selects_by_attribute {
        return false;
    }

    match name {
        "mergeStyles" => features.has_style_element,
        "inlineStyles" => features.has_style_element,
        "minifyStyles" => features.has_style_element || features.has_style_attr,
        "convertStyleToAttrs" => features.has_style_attr,
        "removeStyleElement" => features.has_style_element,
        "cleanupEnableBackground" => features.has_enable_background || features.has_style_attr,
        "moveGroupAttrsToElems"
        | "moveElemsAttrsToGroup"
        | "removeNonInheritableGroupAttrs"
        | "collapseGroups" => features.has_group,
        _ => true,
    }
}

pub(crate) fn is_enabled(descriptor: &PluginDescriptor, options: &OptimizeOptions) -> bool {
    if options.disable.contains(descriptor.name) {
        return false;
    }

    if options.enable.contains(descriptor.name) {
        return true;
    }

    descriptor.enabled_by_default
}

fn build_plugin(name: &str, options: &OptimizeOptions) -> Box<dyn Plugin> {
    let precision = options.precisions.get(name).copied();
    let precision = precision.unwrap_or(options.precision);
    match name {
        "removeDoctype" => Box::new(RemoveDoctype),
        "removeXMLProcInst" => Box::new(RemoveXMLProcInst),
        "removeComments" => Box::new(RemoveComments),
        "removeMetadata" => Box::new(RemoveMetadata),
        "removeTitle" => Box::new(RemoveTitle),
        "removeDesc" => Box::new(RemoveDesc),
        "removeEditorsNSData" => Box::new(RemoveEditorsNSData),
        "removeScriptElement" => Box::new(RemoveScriptElement),
        "removeRasterImages" => Box::new(RemoveRasterImages),
        "removeStyleElement" => Box::new(RemoveStyleElement),
        "mergeStyles" => Box::new(MergeStyles),
        "inlineStyles" => Box::new(InlineStyles),
        "minifyStyles" => Box::new(MinifyStyles),
        "convertStyleToAttrs" => Box::new(ConvertStyleToAttrs),
        "cleanupAttrs" => Box::new(CleanupAttrs),
        "removeUselessStrokeAndFill" => Box::new(RemoveUselessStrokeAndFill),
        "cleanupEnableBackground" => Box::new(CleanupEnableBackground),
        "removeDeprecatedAttrs" => Box::new(RemoveDeprecatedAttrs),
        "removeXlink" => Box::new(RemoveXlink),
        "removeViewBox" => Box::new(RemoveViewBox),
        "removeXMLNS" => Box::new(RemoveXMLNS),
        "removeOffCanvasPaths" => Box::new(RemoveOffCanvasPaths),
        "reusePaths" => Box::new(ReusePaths),
        "removeDimensions" => Box::new(RemoveDimensions),
        "moveGroupAttrsToElems" => Box::new(MoveGroupAttrsToElems),
        "moveElemsAttrsToGroup" => Box::new(MoveElemsAttrsToGroup),
        "convertOneStopGradients" => Box::new(ConvertOneStopGradients),
        "cleanupIds" => Box::new(options.params.cleanup_ids.clone()),
        "removeUselessDefs" => Box::new(RemoveUselessDefs),
        "removeEmptyContainers" => Box::new(RemoveEmptyContainers),
        "removeHiddenElems" => Box::new(RemoveHiddenElems),
        "removeEmptyText" => Box::new(RemoveEmptyText),
        "collapseGroups" => Box::new(CollapseGroups),
        "convertEllipseToCircle" => Box::new(ConvertEllipseToCircle),
        "convertShapeToPath" => Box::new(ConvertShapeToPath),
        "convertPathData" => Box::new(ConvertPathData {
            float_precision: precision,
            leading_zero: true,
            ..Default::default()
        }),
        "convertTransform" => Box::new(ConvertTransform {
            float_precision: precision,
            // An angle acts like a factor, see `linear_precision`.
            deg_precision: precision.max(2),
            ..Default::default()
        }),
        "cleanupNumericValues" => Box::new(CleanupNumericValues {
            float_precision: precision,
            remove_px: true,
            leading_zero: true,
        }),
        "cleanupListOfValues" => Box::new(CleanupListOfValues {
            float_precision: precision,
            default_px: true,
            convert_to_px: true,
            leading_zero: true,
        }),
        "removeUnknownsAndDefaults" => Box::new(RemoveUnknownsAndDefaults::default()),
        "removeNonInheritableGroupAttrs" => Box::new(RemoveNonInheritableGroupAttrs),
        "mergePaths" => Box::new(MergePaths),
        "convertColors" => Box::new(ConvertColors),
        "removeEmptyAttrs" => Box::new(RemoveEmptyAttrs),
        "removeUnusedNS" => Box::new(RemoveUnusedNS),
        "sortAttrs" => Box::new(SortAttrs),
        "sortDefsChildren" => Box::new(SortDefsChildren),
        _ => unreachable!("unknown plugin: {name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[test]
    fn test_unknown_plugin_names() {
        let mut options = OptimizeOptions::default();
        options.enable.insert("missingA".to_string());
        options.disable.insert("missingB".to_string());
        options.disable.insert("missingA".to_string());

        assert_eq!(
            unknown_plugin_names(&options),
            vec!["missingA".to_string(), "missingB".to_string()]
        );
    }

    #[test]
    fn test_merge_paths_enabled_by_default() {
        let descriptor = plugin_descriptors()
            .iter()
            .find(|descriptor| descriptor.name == "mergePaths")
            .unwrap();

        assert!(descriptor.enabled_by_default);
    }

    #[test]
    fn test_convert_style_to_attrs_disabled_by_default() {
        let descriptor = plugin_descriptors()
            .iter()
            .find(|descriptor| descriptor.name == "convertStyleToAttrs")
            .unwrap();

        assert!(!descriptor.enabled_by_default);
    }

    #[test]
    fn test_style_pipeline_runs_when_style_is_present() {
        let mut doc =
            parser::parse("<svg><style>.a { fill: red; }</style><rect class=\"a\"/></svg>")
                .unwrap();

        apply_default_pipeline(&mut doc, &OptimizeOptions::default());

        assert_eq!(
            printer::print(&doc),
            "<svg><rect style=\"fill:red\"/></svg>"
        );
    }

    #[test]
    fn test_style_pipeline_inlines_after_minifying_stylesheet() {
        let mut doc = parser::parse(
            "<svg><style>/* comment */ .a { fill : red ; stroke : blue ; }</style><path class=\"a\" d=\"M0 0\"/></svg>",
        )
        .unwrap();

        apply_default_pipeline(&mut doc, &OptimizeOptions::default());

        assert_eq!(
            printer::print(&doc),
            "<svg><path d=\"M0 0\" style=\"fill:red;stroke:#00f\"/></svg>"
        );
    }
}
