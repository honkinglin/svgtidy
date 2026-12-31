# Migrating from SVGO

Plugins have the same names as in [SVGO](https://svgo.dev) 4, and svgtidy reads the `plugins` of an
SVGO configuration. What it can not do is an error, so nothing is ignored silently.

## JavaScript

```diff
-import { optimize } from 'svgo';
+import { optimize } from 'svgtidy';

-const { data } = optimize(svg, { multipass: true });
+const data = optimize(svg);
```

- `optimize` returns a string. `optimizeWithStats` returns an object with `data`, the sizes and the
  plugins that changed something.
- Invalid SVG is returned as it is. With `strict: true` it throws, as in SVGO.
- `multipass` is on by default.
- There is no `path` and no `datauri`.

## Configuration

`svgo.config.js` becomes `svgtidy.config.json`: the content of `export default`, as JSON.

```json
{
  "floatPrecision": 2,
  "plugins": [
    {
      "name": "preset-default",
      "params": {
        "overrides": {
          "removeDesc": false,
          "cleanupIds": { "preserve": ["logo"] }
        }
      }
    },
    "removeDimensions",
    { "name": "prefixIds", "params": { "prefix": "home", "delim": "-" } }
  ]
}
```

That is the same as this, in svgtidy's own way:

```json
{
  "precision": 2,
  "enable": ["removeDimensions"],
  "disable": ["removeDesc"],
  "cleanupIds": { "preserve": ["logo"] },
  "prefixIds": "home-"
}
```

These parameters are supported:

| Plugin | Parameters |
| :--- | :--- |
| `preset-default` | `overrides`, `floatPrecision` |
| `cleanupIds` | `preserve`, `preservePrefixes`, `remove`, `minify` |
| `convertPathData`, `convertTransform`, `cleanupNumericValues`, `cleanupListOfValues` | `floatPrecision` |
| `prefixIds` | `prefix` as a string, `delim` |
| `removeAttrs` | `attrs`, with `*`, `.*` and `(a\|b)` instead of any regular expression, and no values |
| `removeElementsByAttr` | `id`, `class` |
| `addAttributesToSVGElement` | `attribute`, `attributes` |
| `addClassesToSVGElement` | `className`, `classNames` |

`js2svg` only knows `pretty`. There are no custom plugins, and no `removeAttributesBySelector`.

## Differences by default

`preset-default` stands for the plugins that svgtidy runs by default. They are those of SVGO, and:

- `removeTitle`. Turn it off if you inline images that need a title for screen readers.
- `removeScriptElement` (`removeScripts` in SVGO), `cleanupListOfValues` and
  `convertOneStopGradients`.

The order of `plugins` does not matter: they always run in
[the same order](https://github.com/honkinglin/svgtidy/blob/main/docs/plugins.md).

svgtidy does not do some things that SVGO does because they can be visible, for example merging paths
with strokes in `currentColor`, which overlap if the page sets a translucent color.

## Command line

**`svgo icon.svg` overwrites the file; `svgtidy icon.svg` prints the result.** Use `--in-place` to
overwrite.

| SVGO | svgtidy |
| :--- | :--- |
| `svgo a.svg` | `svgtidy a.svg --in-place` |
| `svgo a.svg -o b.svg` | `svgtidy a.svg -o b.svg` |
| `svgo -r -f icons -o dist` | `svgtidy icons -o dist` |
| `svgo - < a.svg` | `svgtidy - < a.svg` |
| `svgo -p 2 --pretty a.svg` | `svgtidy -p 2 --pretty a.svg -i` |
| `svgo --config svgo.config.mjs` | `svgtidy --config svgtidy.config.json` |

New is `--check`, which fails if a file is not optimized yet, for CI.

## Bundlers

| Instead of | Use |
| :--- | :--- |
| `vite-plugin-svgo` | `vite-plugin-svgtidy` |
| `svgo-loader` | `svgtidy-loader` |
| `rollup-plugin-svgo` | `svgtidy/rollup` with `as: 'markup'` |
