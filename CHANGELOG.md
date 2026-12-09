# Changelog

## 0.1.6 (unreleased)

0.1.5 was published to crates.io only; npm users go straight from 0.1.4 to 0.1.6, so both
releases are listed here.

### Breaking

- npm: the package is now built for bundlers and Node.js instead of `--target web`. Call
  `optimize()` directly; there is no `init()` default export any more.
- Vite plugin (0.2.0): `import url from './a.svg'` returns a URL again, as in plain Vite. Use
  `./a.svg?raw` to get the optimized markup.
- `removeRasterImages` is now off by default, as in SVGO: embedded images are visible content.
- The parser rejects unclosed and mismatched tags. The CLI reports an error; `optimize()`
  returns the input unchanged.

### Fixed

- Paths: coordinate pairs after `M`/`m` were turned into moves instead of lines, so
  `M0 0 10 10 20 0` lost its segments; relative commands after `z` were placed from the wrong
  point.
- `<style>` inside `<defs>` was removed while its classes were still in use.
- Sprite sheets: `<symbol>` elements with ids that nothing in the file uses were removed or lost
  their ids.
- `cleanupIds` could give two elements the same id.
- Group transforms were moved onto children of groups with `clip-path`, `mask`, `filter` or
  `url()` paints, onto children with ids, and onto every child of multi-child groups.
- Animated shapes (`<animate>`, `<set>`, or an animation targeting their id) were converted to
  paths or circles, breaking the animation.
- `convertShapeToPath`: shapes with `%`/`em` values, negative sizes or invalid `points` were
  converted wrongly; `-0` was printed.
- `<foreignObject>` was removed together with scripts; it is kept now (scripts inside it are
  still removed).
- Attribute values containing `"` produced invalid XML.
- Internal DTD entities (`<!ENTITY red "#f00">`) are expanded instead of left dangling after
  the DOCTYPE is removed; entity bombs and external entities are rejected.
- A precision of 10 or more crashed.
- Transforms are never written longer than the original, and rotations are written as
  `rotate()`.
- CLI: a directory input without `-o` now errors instead of silently doing nothing; failures
  are reported and exit with code 1.

### Added

- `optimize(svg, { precision, enable, disable })` in JavaScript, with TypeScript types.
- Options for the Vite plugin and the webpack loader.
- Repeated path commands are dropped (`l1 1l2 2` → `l1 1 2 2`).
- `color` attributes are minified by `convertColors`.

### Changed

- Dependencies updated (wasm-bindgen 0.2.130, walkdir 3, criterion 0.8, ...).
- The npm workflow publishes the CI-built `pkg/` with npm trusted publishing.
