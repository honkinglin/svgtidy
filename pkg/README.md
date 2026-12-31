# ![Logo](logo.svg)

![CI](https://github.com/honkinglin/svgtidy/actions/workflows/ci.yml/badge.svg)
![License](https://img.shields.io/badge/license-MIT-blue.svg)
![Crates.io Version](https://img.shields.io/crates/v/svgtidy)
![NPM Version](https://img.shields.io/npm/v/svgtidy)

> **svgtidy** is a high-performance SVG optimizer written in Rust.

It removes redundant information from SVG files (like comments, metadata, and hidden elements) and creates a minimized, cleaner version without affecting rendering.

Coming from [SVGO](https://github.com/svg/svgo)? See the [migration guide](https://github.com/honkinglin/svgtidy/blob/main/docs/migrating-from-svgo.md).

---

## ⚡ Features

- **Fast**: Built with Rust, `quick-xml` and `rayon`.
- **Batch Processing**: Parallel directory scanning and optimization.
- **AST-based**: Robust DOM-like mutations.
- **Configurable**: Presets, a config file, and a switch and parameters for each plugin. Reads configurations of SVGO.
- **Bundlers**: Vite, webpack, Rspack, Next.js, Rollup and esbuild.
- **Cross-Platform**: Runs on CLI, Node.js, and in the browser (WASM).

## 🚀 Installation & Usage

### 📦 Node.js / Web (WASM)

Use `svgtidy` directly in your JavaScript/TypeScript projects.

```bash
npm install svgtidy
```

**Usage:**

```javascript
import { optimize, optimizeWithStats } from 'svgtidy';

const svg = '<svg>...</svg>';
const optimized = optimize(svg);
console.log(optimized);

// With options
optimize(svg, {
  precision: 2,                // decimal places (default: 3)
  disable: ['removeTitle'],    // turn plugins off
  enable: ['removeXMLNS'],     // turn on plugins that are off by default
  pretty: true,                // indent the output
  strict: true,                // throw if the SVG is not valid XML
});

// What it did
const { data, inputSize, outputSize, plugins } = optimizeWithStats(svg);
```

See [Configuration](#configuration) for all options.

Invalid XML is returned unchanged unless `strict` is set; invalid options (such as an unknown option or plugin name) throw.
The package works in bundlers, browsers and Node.js (a Node build is picked automatically).

### 🦀 CLI (Command Line)

Install the binary tool using Rust's cargo:

```bash
# Install from crates.io (Recommended)
cargo install svgtidy

# Or build from source
git clone https://github.com/honkinglin/svgtidy.git
cd svgtidy
cargo install --path .
```

**Usage:**

```bash
# One file
svgtidy input.svg -o output.svg

# A directory with everything in it, or a glob
svgtidy icons/ -o dist/
svgtidy 'src/**/*.svg' --in-place

# From stdin to stdout
cat input.svg | svgtidy - > output.svg

# In CI: fails if a file is not optimized yet
svgtidy icons/ --check

# Only show what it would save
svgtidy icons/ --dry-run
```

It prints the sizes of each file and in total, unless there is `--quiet`. The exit code is 1 if a file
could not be optimized; the others are written nevertheless.

### ⚡ Vite

Install the dedicated Vite plugin:

```bash
npm install vite-plugin-svgtidy
```

**Usage (`vite.config.js`):**

```javascript
import svgtidy from 'vite-plugin-svgtidy';

export default {
  plugins: [svgtidy({ precision: 2, disable: ['removeTitle'] })]
}
```

- `import url from './icon.svg'` still returns a URL. In production builds the SVG is optimized and inlined as a data URL when it is under `build.assetsInlineLimit`, like Vite does by default.
- `import markup from './icon.svg?raw'` returns the optimized markup.
- SVGs referenced from CSS are optimized in the build output.
- In dev, SVGs are optimized when they are served, so that they look like in production. Turn this off with `svgtidy({ dev: false })`. Files in `public` stay as they are, in dev and in builds.

### Rollup

The plugin is part of the `svgtidy` package.

```javascript
// rollup.config.js
import svgtidy from 'svgtidy/rollup';

export default {
  plugins: [svgtidy({ precision: 2 })]
}
```

`import icon from './icon.svg'` gives a data URL, or the markup with `as: 'markup'`. With `as: false`
another plugin handles imports. SVG files that other plugins add to the output are optimized, too.

### esbuild

Part of the `svgtidy` package. The loader that is set for `.svg` decides what an import gives
(`dataurl` if there is none).

```javascript
import { build } from 'esbuild';
import svgtidy from 'svgtidy/esbuild';

await build({
  entryPoints: ['src/index.js'],
  bundle: true,
  outdir: 'dist',
  loader: { '.svg': 'file' },
  plugins: [svgtidy({ precision: 2 })],
});
```

### webpack and Rspack

```bash
npm install svgtidy-loader
```

```javascript
// webpack.config.js or rspack.config.js
module.exports = {
  module: {
    rules: [
      {
        test: /\.svg$/,
        type: 'asset',
        use: [{ loader: 'svgtidy-loader', options: { precision: 2 } }]
      }
    ]
  }
}
```

### Next.js

Install `svgtidy-loader`, too.

```javascript
// next.config.mjs
export default {
  turbopack: {
    rules: { '*.svg': { loaders: ['svgtidy-loader'], as: '*.svg' } }
  }
}
```

With `next build --webpack`, imports of SVG files give the URL instead of an object for `next/image`:

```javascript
export default {
  webpack(config) {
    config.module.rules.push({ test: /\.svg$/, type: 'asset/resource', use: ['svgtidy-loader'] });
    return config;
  }
}
```

<a id="configuration"></a>

## ⚙️ Configuration

The CLI reads `svgtidy.config.json` from the current directory or one above it. These are the same
options as in JavaScript:

```json
{
  "preset": "default",
  "precision": 3,
  "disable": ["removeTitle"],
  "enable": ["removeDimensions"],
  "cleanupIds": { "preserve": ["logo"], "preservePrefixes": ["icon-"] }
}
```

| Option | |
| :--- | :--- |
| `preset` | `default`; `safe` keeps all elements, ids, titles and descriptions, for images that scripts or styles work with; `aggressive` adds plugins whose output needs a current browser, and rounds to 2 decimals |
| `precision` | Decimal places, 3 by default |
| `enable`, `disable` | [Plugins](https://github.com/honkinglin/svgtidy/blob/main/docs/plugins.md) to turn on and off |
| `cleanupIds` | Ids to keep: `preserve`, `preservePrefixes`; `remove: false` and `minify: false` turn off one half |
| `prefixIds` | A prefix for ids and classes, for several SVGs in one page |
| `removeAttrs` | Attributes to remove, such as `data-*` or `path:fill` |
| `removeElementsByAttr` | `{ "id": ["bg"], "class": ["guide"] }` |
| `addAttributesToSVGElement` | `{ "aria-hidden": "true" }` |
| `addClassesToSVGElement` | `["icon"]` |
| `multipass` | Run again until the output stops getting smaller, `true` by default |
| `pretty` | Indent the output |
| `plugins` | The list of an SVGO configuration, see [Migrating from SVGO](https://github.com/honkinglin/svgtidy/blob/main/docs/migrating-from-svgo.md) |

Unknown options are errors. Options on the command line win over the file.

### Command line options

```text
Usage: svgtidy [OPTIONS] <INPUT>...

Arguments:
  <INPUT>...  Files, directories (searched for .svg files) or quoted glob patterns; `-` reads from stdin

Options:
  -o, --output <OUTPUT>             Output file, or directory if there can be several files. Without it, a single file is written to stdout
  -i, --in-place                    Overwrite the input files
      --check                       Write nothing, and exit with code 1 if a file is not optimized yet
      --dry-run                     Write nothing, only report the sizes
  -q, --quiet                       Report errors only
  -c, --config <FILE>               Configuration file [default: svgtidy.config.json in this directory or one above]
      --no-config                   Don't look for a configuration file
      --preset <PRESET>             Set of plugins to start from: safe, default or aggressive
  -p, --precision <PRECISION>       Set numeric precision [default: 3]
      --enable <ENABLE>             Enable specific plugins (comma-separated list)
      --disable <DISABLE>           Disable specific plugins (comma-separated list)
      --prefix-ids <PREFIX>         Put this in front of all ids and class names (prefixIds)
      --remove-attrs <PATTERN>      Remove attributes, as `attribute` or `element:attribute` with `*` as a wildcard (comma-separated list, removeAttrs)
      --remove-elements <SELECTOR>  Remove elements by `#id` or `.class` (comma-separated list, removeElementsByAttr)
      --add-attribute <NAME=VALUE>  Add an attribute to the root element, can be repeated (addAttributesToSVGElement)
      --add-class <CLASS>           Add classes to the root element (comma-separated list, addClassesToSVGElement)
      --pretty                      Pretty print output (disable minification)
  -h, --help                        Print help
  -V, --version                     Print version
```

## 🔌 Plugins

`svgtidy` enables these plugins by default to ensure maximum reduction:

| Plugin Name | Description |
| :--- | :--- |
| `removeDoctype` | Removes `<!DOCTYPE>` declaration. |
| `removeXMLProcInst` | Removes `<?xml ... ?>` instructions. |
| `removeComments` | Removes comments. |
| `removeMetadata` | Removes `<metadata>` elements. |
| `removeTitle` | Removes `<title>` elements. |
| `removeDesc` | Removes `<desc>` elements. |
| `removeEditorsNSData`| Removes editor namespaced attributes (Inkscape, etc.). |
| `cleanupAttrs` | Trims attribute whitespace. |
| `mergeStyles` | Merges adjacent compatible `<style>` elements. |
| `inlineStyles` | Inlines simple unique stylesheet rules into `style` attributes. |
| `minifyStyles` | Minifies safely parseable CSS in `<style>` and `style` attributes. |
| `mergePaths` | Merges adjacent paths with the same attributes, if they do not overlap or only have an opaque stroke. |
| `convertShapeToPath` | Converts selected basic shapes (rect, line, poly*) to path. |
| `convertPathData` | Writes path data in its shortest form: relative commands, precision, shorthands, arcs instead of curves, transforms applied to the coordinates. |
| `convertTransform` | Collapses multiple transforms into one. |
| `removeNonInheritableGroupAttrs` | Removes non-inheritable presentation attributes from `<g>`. |
| `cleanupEnableBackground` | Removes or simplifies deprecated `enable-background` when safe. |
| `removeHiddenElems` | Removes hidden elements (`display="none"`). |
| `removeEmptyText` | Removes empty text nodes. |
| `convertColors` | Converts colors (rgb to hex, etc.). |
| `collapseGroups` | Removes redundant `<g>` tags, moving their attributes to an only child. |
| `removeDeprecatedAttrs` | Removes `version`, `baseProfile` and the like from the root element. |
| `moveGroupAttrsToElems`| Moves attributes from groups to elements. |
| `moveElemsAttrsToGroup`| Moves common attributes from elements to groups. |

[docs/plugins.md](https://github.com/honkinglin/svgtidy/blob/main/docs/plugins.md) describes all plugins, with an example for each.

All of them run again until the output stops getting smaller.

These are off by default, because they can change how an image looks or behaves; turn them on with `enable`:

| Plugin Name | Description |
| :--- | :--- |
| `removeDimensions` | Drops `width`/`height` when there is a `viewBox`, so the image fills its container. |
| `removeViewBox` | Drops a `viewBox` that is the same as `width` and `height`; the image can't be resized with CSS then. |
| `removeXMLNS` | Drops `xmlns`, for SVG that is inlined in HTML. |
| `removeXlink` | Replaces `xlink:href` with `href` (needs SVG 2 support). |
| `removeOffCanvasPaths` | Removes paths outside of the `viewBox`. |
| `reusePaths` | Replaces repeated paths with `<use>`. |
| `convertStyleToAttrs` | Converts `style` to presentation attributes. |
| `removeRasterImages`, `removeStyleElement` | Remove embedded images and stylesheets. |

## 📊 Benchmarks

Measured on an Apple M3 Pro, with SVGO 4.

- **Command line**: 5,808 Tabler icons in 0.32 s, SVGO needs 1.44 s (4.5x).
- **WebAssembly in Node.js**: 2 to 3 times as fast as SVGO with `multipass`, on about 500 files each
  of Tabler, Lucide, Twemoji, Devicon, Simple Icons and OpenMoji. SVGO with a single pass, its default,
  takes about as long as svgtidy, which runs several.

Size, compared with SVGO's default preset on about 300 files of each set: Tabler 6% smaller, OpenMoji
3%, Twemoji 2%, Simple Icons 2%, Devicon 1%, Material Symbols the same, Lucide 2% larger.

## 🛠 Development

### Build WASM locally

The JS test scripts use the package in `pkg/`. After changing Rust code, rebuild it with:

```bash
./scripts/build-pkg.sh
```

### Running Tests

- **Rust**: `cargo test`. This includes a render test: every SVG in `test-cases/` and [`tests/corpus/`](tests/corpus/README.md) is rendered with [resvg](https://github.com/linebender/resvg) before and after optimizing, and the pixels are compared. Run it on your own files with `SVGTIDY_CORPUS=path/to/svgs cargo test --release --test render_test`.
- **JS/WASM**: `npm --prefix npm test`, and `npm --prefix npm run test:integrations` for the bundlers (after `npm install` in `npm/`)
- **Plugin docs**: a test compares the examples in `docs/plugins.md` with the real output; `UPDATE_DOCS=1 cargo test --test docs_test` updates them.
- **Fuzzing** (needs nightly Rust and [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)):

  ```bash
  mkdir -p fuzz/corpus/optimize
  cargo +nightly fuzz run optimize fuzz/corpus/optimize tests/corpus/resvg test-cases -- -dict=fuzz/svg.dict -max_len=3000
  ```

  On macOS, put `RUSTFLAGS="-Clink-arg=-Wl,-undefined,dynamic_lookup"` in front and add `-s none` after `run`.

### Refreshing pkg

Regenerate the checked-in npm package with:

```bash
./scripts/build-pkg.sh
```

The script builds the bundler target into `pkg/` and a Node.js target into `pkg/node/`, adds an `exports` map that picks the Node build under Node, and removes the `.gitignore` files `wasm-pack` creates so `pkg/` stays tracked in git. CI fails if `pkg/` was not rebuilt after a change to the sources (it compares `pkg/source-hash`), and runs the JS tests against a fresh build.

### Comparing Against SVGO

Install `svgo` in the npm workspace:

```bash
npm --prefix npm install --save-dev svgo
```

Then compare `svgtidy` against SVGO on the default `test-cases/` corpus:

```bash
npm --prefix npm run compare:svgo
```

You can also point it at a specific file or directory and control the number of timing iterations:

```bash
npm --prefix npm run compare:svgo -- ../test-cases --iterations 50
```

### Releasing

1. In `CHANGELOG.md`, rename the `Unreleased` section to the new version.
2. Set that version in `Cargo.toml`, run `./scripts/build-pkg.sh` and commit everything.
3. Push to `main`. CI publishes to crates.io and npm, tags the commit and creates a GitHub release with the changelog section as its notes.

## 🤝 Contributing

Contributions are welcome! See [ROADMAP.md](ROADMAP.md) for what is planned (many missing plugins are good first issues) and [CHANGELOG.md](CHANGELOG.md) for what changed.

1.  Fork the repository.
2.  Create a feature branch.
3.  Submit a Pull Request.

## 📄 License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.
