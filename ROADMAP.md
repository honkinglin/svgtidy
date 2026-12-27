# svgtidy Roadmap

svgtidy aims to be the SVG optimizer you can trust to run on every build: **as small as SVGO
or smaller, much faster, and never changing how an SVG renders.** This roadmap lists what is
planned, roughly in priority order. Items marked _good first issue_ are self-contained.

Where we stand (0.1.6, measured with `npm/compare-svgo.mjs` on `test-cases/` plus extra edge
cases): output is about 2% smaller than SVGO's default preset in total, and optimizing is about
3.5× faster per file in WASM. That corpus is small, though; the first priority is to prove
correctness on real-world files.

## P0: Correctness and trust

The promise "without affecting rendering" has to be checked by machines, not by review.

- **Render regression tests in CI.** Render each corpus file before and after optimizing with
  [`resvg`](https://github.com/linebender/resvg) (as a dev-dependency) and fail on pixel
  differences above a small threshold. This is how the 0.1.6 bugs were found, by hand, with
  headless Chrome; it should run on every PR.
- **A real-world corpus.** Add permissively licensed icon sets and illustrations (for example
  Tabler, Lucide, Material Symbols, Inkscape and Illustrator exports) to the render tests and to
  the SVGO comparison.
- **Fuzzing.** A `cargo-fuzz` target over parse → optimize → print that checks: no panics,
  output is well-formed XML, and optimizing twice gives the same result as optimizing once.
- **Idempotency and validity checks in the integration tests** for every file in
  `test-cases/` (optimize(optimize(x)) == optimize(x), output parses).
- **Replace `xmlparser`**, which is no longer maintained, with a maintained tokenizer (for
  example `quick-xml`), keeping entity and namespace handling covered by tests.
- **Reproducible releases.** `pkg/*.wasm` cannot match byte for byte between macOS and the Linux
  CI runner (wasm-bindgen embeds its own build id; dependency paths are embedded too), so CI tests a fresh
  build but does not notice when the committed `pkg/` is stale. Either
  stop committing the `.wasm` files and build them only in CI, or compare everything in `pkg/`
  except the binaries. Then add release automation (for example release-please) driven by
  `CHANGELOG.md`.

### Known issues not yet fixed

- `removeEmptyContainers` can remove an empty `<g id="x">` that an `<a href="#x">` points to.
- CSS moved from a CDATA `<style>` into a `style` attribute is not XML-escaped for `&`.
- `convertColors` ignores colors inside `style` attributes, `rgb()` with percentages and
  `hsl()`.
- The Vite plugin does not optimize URL imports in dev (only in builds).

## P1: Smaller output

Gaps found by comparing with SVGO, largest first:

- **Apply transforms to path data** (SVGO's `applyTransforms`): bake a `transform` into the
  path's coordinates when that is shorter and safe (no strokes affected by non-uniform scale).
- **Merge paths by default.** `mergePaths` is off; turn it on once it checks, like SVGO, that
  merged paths do not overlap and share all attributes.
- **A real CSS engine** for `minifyStyles` and `inlineStyles`, such as
  [`lightningcss`](https://lightningcss.dev): combinators (`.a > .b`), `@media`, specificity
  and `!important`. Today any stylesheet that is not simple is left untouched.
- **Better path data**: compact arc flags (`a5 5 0 0110 10`), turn straight curves into lines,
  drop zero-length segments, turn curves into arcs where shorter (`makeArcs`).
- **Smarter group collapsing**: move attributes from a single-child group onto the child
  (e.g. `<g filter><g fill><path/></g></g>`).
- **Missing SVGO plugins**: `removeDeprecatedAttrs`, `removeOffCanvasPaths`, `reusePaths`,
  `removeXlink` (`xlink:href` → `href`), `prefixIds`, `removeAttrs`, `removeElementsByAttr`,
  `addAttributesToSVGElement` / `addClassesToSVGElement`, `removeViewBox`, `removeXMLNS`.
  Each is a good first issue.
- **Multipass**: run the pipeline until the output stops shrinking.

## P2: Developer experience

- **Configuration**: a config file (`svgtidy.config.json`), per-plugin parameters (e.g.
  `cleanupIds: { preserve: [...] }`), and presets (`safe`, `default`, `aggressive`). Accept
  SVGO-style configs to make migrating easy.
- **CLI**: stdin/stdout (`-`), globs, `--check` (exit non-zero if files would change, for CI),
  `--dry-run`, a size report per file and in total, `--quiet`, and an explicit `--in-place`.
- **JS API**: return stats (input/output size, plugins applied) alongside the output; an option
  to throw on invalid input instead of returning it unchanged.
- **More integrations**: Rollup, esbuild, Rspack, Next.js; optimize in Vite dev mode too.
- **Playground**: plugin toggles and precision, a side-by-side render, a text diff and
  shareable links.
- **Docs**: one page per plugin with before/after examples, a migration guide from SVGO, and
  examples on docs.rs.

## P3: Project health

- `CONTRIBUTING.md`, issue and PR templates, a code of conduct.
- A benchmark job that tracks speed and size against SVGO over time.
- A definition of 1.0: stable plugin names and config format, the render tests passing on the
  real-world corpus, and a versioning policy.
