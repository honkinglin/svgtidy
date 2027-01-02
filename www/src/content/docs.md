# Documentation

**svgtidy** is a high-performance SVG optimizer written in Rust. It removes redundant information from SVG files (like comments, metadata, and hidden elements) and creates a minimized, cleaner version without affecting rendering.

## 🚀 Installation

For JavaScript projects:
```bash
npm install svgtidy
```

The command line program runs without installing anything, if there is Node.js:
```bash
npx svgtidy icons/ -o dist/
```

The native program does the same and is faster for many files. Download it from the
[latest release](https://github.com/honkinglin/svgtidy/releases/latest), or get it with
[Rust](https://www.rust-lang.org/tools/install):
```bash
cargo install svgtidy
```

## 🛠 Command Line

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

### All Options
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

## 📦 JavaScript

Works in browsers, in Node.js and in bundlers.

```javascript
import { optimize, optimizeWithStats } from 'svgtidy';

const output = optimize('<svg>...</svg>');

// With options
optimize('<svg>...</svg>', { precision: 2, disable: ['removeTitle'] });

// With the sizes and the plugins that changed something
const { data, inputSize, outputSize, plugins } = optimizeWithStats('<svg>...</svg>');
```

Invalid XML is returned unchanged; with `strict: true` it throws.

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

## 🧩 Bundlers

### Vite
```bash
npm install vite-plugin-svgtidy
```
```javascript
// vite.config.js
import svgtidy from 'vite-plugin-svgtidy';

export default {
  plugins: [svgtidy()]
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

## 🔌 Plugins

[All plugins, with an example for each](https://github.com/honkinglin/svgtidy/blob/main/docs/plugins.md)

## 🔁 Coming from SVGO

Plugins have the same names, and `plugins` of an SVGO configuration works here, too. The
[migration guide](https://github.com/honkinglin/svgtidy/blob/main/docs/migrating-from-svgo.md) lists the differences.
