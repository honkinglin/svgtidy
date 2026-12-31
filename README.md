# ![Logo](logo.svg)

![CI](https://github.com/honkinglin/svgtidy/actions/workflows/ci.yml/badge.svg)
![License](https://img.shields.io/badge/license-MIT-blue.svg)
![Crates.io Version](https://img.shields.io/crates/v/svgtidy)
![NPM Version](https://img.shields.io/npm/v/svgtidy)

> **svgtidy** is a high-performance SVG optimizer written in Rust.

It removes redundant information from SVG files (like comments, metadata, and hidden elements) and creates a minimized, cleaner version without affecting rendering.

Compared to [SVGO](https://github.com/svg/svgo), `svgtidy` is designed to be fast while preserving SVG semantics.

---

## ⚡ Features

- **Blazing Fast**: Built with Rust, `quick-xml` and `rayon`.
- **Batch Processing**: Parallel directory scanning and optimization.
- **AST-based**: Robust DOM-like mutations.
- **Configurable**: Toggle plugins, set precision, and precision formatting.
- **Cross-Platform**: Runs on CLI, Node.js, and in the browser (WASM).

## 🚀 Installation & Usage

### 📦 Node.js / Web (WASM)

Use `svgtidy` directly in your JavaScript/TypeScript projects.

```bash
npm install svgtidy
```

**Usage:**

```javascript
import { optimize } from 'svgtidy';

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
```

Some plugins take parameters, and run when these are set:

```javascript
optimize(svg, {
  prefixIds: 'home-',                               // for several SVGs in one page
  removeAttrs: ['data-*', 'path:fill'],             // attribute or element:attribute
  removeElementsByAttr: { id: ['bg'], class: ['guide'] },
  addAttributesToSVGElement: { 'aria-hidden': 'true' },
  addClassesToSVGElement: ['icon'],
});
```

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
# Optimize a single file
svgtidy input.svg -o output.svg

# Optimize a directory (recursive, -o is required; failures exit with code 1)
svgtidy icons/ -o dist/

# Set precision and disable specific plugins
svgtidy input.svg -o output.svg -p 5 --disable removeTitle
```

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
- In dev, URL imports serve the original file.

### 📦 Webpack

Install the Webpack loader:

```bash
npm install svgtidy-loader
```

**Usage (`webpack.config.js`):**

```javascript
module.exports = {
  module: {
    rules: [
      {
        test: /\.svg$/,
        use: [
          {
            loader: 'svgtidy-loader',
            options: { precision: 2, disable: ['removeTitle'] }
          }
        ]
      }
    ]
  }
}
```

## ⚙️ Configuration (CLI)

```text
Usage: svgtidy [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Input file or directory

Options:
  -o, --output <OUTPUT>    Output file or directory
  -p, --precision <PRECISION>  Set numeric precision [default: 3]
      --enable <ENABLE>    Enable specific plugins (comma-separated)
      --disable <DISABLE>  Disable specific plugins (comma-separated)
      --prefix-ids <PREFIX>         Put this in front of all ids and class names
      --remove-attrs <PATTERN>      Remove attributes, e.g. "data-*,path:fill" (comma-separated)
      --remove-elements <SELECTOR>  Remove elements by #id or .class (comma-separated)
      --add-attribute <NAME=VALUE>  Add an attribute to the root element (repeatable)
      --add-class <CLASS>           Add classes to the root element (comma-separated)
      --pretty             Pretty print output
  -h, --help               Print help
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

*(And more...)*

All of them run again until the output stops getting smaller.

These are off by default, because they can change how an image looks or behaves; turn them on with `--enable`:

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

| Scenario | Input Size | svgtidy Time | vs SVGO (Node) |
| :--- | :--- | :--- | :--- |
| **Simple Icon** | ~0.5 KB | **~16 µs** | **~100x Faster** |
| **Complex SVG** | ~30 KB | **~1 ms** | **~50x Faster** |

## 🛠 Development

### Build WASM locally

The JS test scripts use the package in `pkg/`. After changing Rust code, rebuild it with:

```bash
./scripts/build-pkg.sh
```

### Running Tests

- **Rust**: `cargo test`. This includes a render test: every SVG in `test-cases/` and [`tests/corpus/`](tests/corpus/README.md) is rendered with [resvg](https://github.com/linebender/resvg) before and after optimizing, and the pixels are compared. Run it on your own files with `SVGTIDY_CORPUS=path/to/svgs cargo test --release --test render_test`.
- **JS/WASM**: `npm --prefix npm test`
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
