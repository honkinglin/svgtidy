# Changelog

## Unreleased

### Added

- `npx svgtidy` runs the command line program without Rust. It has the same options and gives the same
  output, byte for byte; the Rust program is faster for many files, as it uses all cores.
- Prebuilt programs for Linux, macOS and Windows in the
  [GitHub releases](https://github.com/honkinglin/svgtidy/releases).

### Fixed

- The output no longer depends on the platform. Curves and rotations could differ slightly between
  operating systems, and between the program and the WebAssembly version, so that `--check` in CI failed
  for files that were optimized elsewhere.
- Patterns with `./`, such as `./icons/*.svg`, write to the same place as without it, and don't
  process a file twice.

## 0.4.3

### Fixed

- Rules in a `<style>` element win over attributes, and plugins no longer forget that, whatever the
  selector and also in `@media`:
  - Elements with `display="none"` or a size of 0 stay if CSS may show them.
  - Empty groups stay if CSS may set a `filter`.
  - Gradients with one stop stay if CSS may set its color.
  - Shapes are not turned into paths if CSS may set their size, position or corners.
  - Attributes stay as they are if a selector such as `[fill="red"]` looks at them.
  - Coordinates keep more decimals if a `transform` in CSS magnifies them.
- The same goes for a `style` attribute that overrides `display` or the size.
- Stylesheets in elements with a prefix, `<svg:style>`, are recognized.
- Ids and references with character references, such as `url(&#35;a)`, are matched.
- Merging stylesheets in CDATA no longer makes the file larger.

### Website

- The playground can [report a problem](https://svgtidy.vercel.app/#report): it compares the images,
  finds the plugin that causes a difference, and fills in the form on GitHub.

## 0.4.2

### Fixed

- Gradients, clip paths and other elements in `<defs>` that only a `<style>` element refers to, as in
  `.a{fill:url(#b)}`, are no longer removed. This is common in files from Illustrator. Thanks to
  [@localnerve](https://github.com/localnerve)!
- References in capitals (`URL(#b)`) or with CSS escapes (`url(#\62 )`) are recognized everywhere.

## 0.4.1

### Added

- Entities that contain elements (`<!ENTITY r "<rect/>">`) are expanded. They were an error before.

### Fixed

- Drawings far away from the origin, which a `transform` brings back, could move a bit, because its
  factors were rounded too much. This is common in files from Inkscape.

## 0.4.0

The Vite plugin and the webpack loader are released as 0.5.0 with this version.

### Added

- Configuration file `svgtidy.config.json` for the CLI, with the same options as in JavaScript.
- Presets: `safe`, `default` and `aggressive`.
- `cleanupIds` takes parameters: `preserve`, `preservePrefixes`, `remove` and `minify`.
- `plugins` accepts the list of an SVGO configuration. See the new
  [migration guide](docs/migrating-from-svgo.md).
- CLI: several inputs, globs, `-` for stdin, `--in-place`, `--check`, `--dry-run`, `--quiet`,
  `--config`, `--no-config` and `--preset`. It reports the size of each file and in total.
- JavaScript: `optimizeWithStats` returns the sizes and the plugins that changed something, and
  `plugins()` lists all plugins.
- Plugins for Rollup and esbuild, as `svgtidy/rollup` and `svgtidy/esbuild`.
- `vite-plugin-svgtidy` optimizes SVGs in dev, too. `dev: false` turns this off.
- [Documentation of all plugins](docs/plugins.md) with examples, and examples on docs.rs.
- Playground: presets, a switch for each plugin, precision, a comparison side by side, a diff, and
  links to share.

### Changed

- `multipass: false` turns off the repeated runs.
- Rust: `OptimizeOptions` has the new fields `multipass` and `precisions`, and there is a new module
  `config`.
- The README said that svgtidy is 50 to 100 times as fast as SVGO. Measured again, it is 4.5 times on
  the command line, and 2 to 3 times as WebAssembly.

## 0.3.1

### Fixed

- `pretty` output added line breaks inside of `<text>`, which show up as spaces
  ([#9](https://github.com/honkinglin/svgtidy/issues/9)).

## 0.3.0

The Vite plugin and the webpack loader are released as 0.4.0 with this version.

Smaller output. Compared with SVGO 4 on about 300 files of each icon set: Tabler 6% smaller,
OpenMoji 3%, Twemoji 2%, Simple Icons 2%, Devicon 1%, Material Symbols the same, Lucide 2% larger.

### Added

- Plugins that are off by default: `removeViewBox`, `removeXMLNS`, `removeXlink`,
  `removeOffCanvasPaths` and `reusePaths`.
- Plugins with parameters: `prefixIds`, `removeAttrs`, `removeElementsByAttr`,
  `addAttributesToSVGElement` and `addClassesToSVGElement`, as JavaScript options and as
  `--prefix-ids`, `--remove-attrs`, `--remove-elements`, `--add-attribute` and `--add-class`.
- `removeDeprecatedAttrs` (on by default) removes `version`, `baseProfile` and similar attributes
  of the root element.

### Changed

- `mergePaths` is on by default. It now merges paths with any attributes they share, but only if
  they do not overlap, or if all they have is a stroke that is known to be opaque.
- `convertPathData`:
  - applies `transform` to the coordinates where that is shorter and looks the same;
  - turns curves into arcs, quadratic curves and lines, and uses `s` and `t`;
  - drops commands that draw nothing, and rounds radii as far as that is not visible;
  - only delicate arcs get more decimals, not the whole path;
  - leaves paths alone that are animated.
- `collapseGroups` moves the attributes of a group to its only child.
- The plugins run again until the output stops getting smaller. This takes about twice as long.
- Rust: `OptimizeOptions` has a new field `params`.

### Fixed

- `cleanupIds`: an id that looks like a color (`fad`) was renamed in `fill="#fad"` too.
- `convertStyleToAttrs`: with a stylesheet in the file, attributes lost against its rules.

## 0.2.1

The Vite plugin and the webpack loader are released as 0.3.0 with this version. Their 0.2.0 still
uses svgtidy 0.1.6, so everything listed under 0.2.0 below, including `removeDimensions` being off
by default, is new for them too.

### Fixed

- `convertTransform`: small scale factors were rounded to 0 or lost digits, most of all with a low
  `precision` ([#3](https://github.com/honkinglin/svgtidy/issues/3)).
- Coordinates in content magnified by a transform keep more decimals, one for each factor of ten
  ([#4](https://github.com/honkinglin/svgtidy/issues/4)).
- With a stylesheet in the file ([#6](https://github.com/honkinglin/svgtidy/issues/6)): groups
  that `g path` or `#id path` select are kept, elements are not removed when a selector depends
  on their position (`:nth-child`, `+`, ...), and attributes are not moved between groups and
  elements.
- A namespace declaration whose value starts with `javascript:` was removed as a script.

### Added

- JavaScript: the options `pretty` and `strict`; `strict` throws on invalid input instead of
  returning it unchanged ([#8](https://github.com/honkinglin/svgtidy/issues/8)).

### Changed

- JavaScript: unknown option names throw. Before, `optimize(svg, { precison: 2 })` ignored the
  typo.

## 0.2.0

Every change is now checked by rendering about 850 SVGs before and after optimizing. Running the
same test over 60,000 icons and illustrations found most of the bugs below.

### Breaking

- `removeDimensions` is now off by default, as in SVGO: without `width` and `height` an image
  fills its container. Enable it with `--enable removeDimensions`. It also no longer touches
  nested `<svg>` elements.
- The parser rejects more malformed input (duplicate attributes, invalid names) and entities that
  contain elements. The CLI reports an error; `optimize()` returns the input unchanged.

### Fixed

- **Some invalid paths, such as `M0 0h1z5 5`, made svgtidy hang.** Paths with syntax errors are
  now left unchanged.
- Paths: rounding could make almost closed arcs disappear or visibly move curves; such paths now
  keep more decimals. Paths are never written longer than the original.
- `cleanupIds` corrupted references to ids that start with another id (`#a1` and `#a10`), and
  missed ids that start with a digit or that animations wait for (`begin="a.end"`).
- `stroke="none"`, `fill="#000"`, `stroke-width` and other default values were removed where the
  element would then inherit something else from a group, a `<use>` or a stylesheet.
- `fill-rule` and `clip-rule` were removed from groups.
- Transforms: lists without separators (`translate(10-5)`) were misread, scale factors were
  rounded too much, and group transforms with a `transform-origin` were moved.
- Elements were removed although they matter: empty masks and other empty elements that are
  referenced, children of `<switch>`, hidden elements that an animation shows, spaces between
  `<tspan>`s.
- Shapes were converted and groups collapsed although a stylesheet selects them by name or
  position.
- CSS: `&quot;` and other references in styles were cut apart, `&` from CDATA was not escaped,
  and stylesheets with `@import` or errors were merged into others.
- `inlineStyles` let rules override others that should win: later rules in the stylesheet, ids over
  classes, and rules in stylesheets it does not understand.
- `convertColors` dropped the reference in `url(#a) rgb(255, 0, 0)`.
- A `px` unit was removed where it makes the value invalid (`offset="0.5px"`), which gave the
  value an effect.

### Added

- `convertColors` converts `rgb()` with percentages and `hsl()`.
- Render tests, a corpus of real-world SVGs, and a fuzz target.

### Changed

- Smaller paths: letters and separators that are not needed are left out.
- The parser is based on `quick-xml` instead of the unmaintained `xmlparser`. Errors have a line
  and column.

## 0.1.6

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
