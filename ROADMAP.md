# svgtidy Roadmap

svgtidy aims to be the SVG optimizer you can trust to run on every build: **as small as SVGO
or smaller, faster, and never changing how an SVG renders.** This roadmap lists what is
planned, roughly in priority order. Items marked _good first issue_ are self-contained.

Where we stand: every push renders about 850 SVGs before and after optimizing and compares the
pixels. On complete icon sets (Tabler, Lucide, Material Symbols, Simple Icons, Twemoji, Devicon,
OpenMoji; about 60,000 files) 5 files differ, each in about 0.03% of the pixels, from rounding
to 3 decimals.

Output compared with SVGO's default preset, on about 300 files of each set: Tabler 6% smaller,
OpenMoji 3%, Twemoji 2%, Simple Icons 2%, Devicon 1%, Material Symbols the same, Lucide 2% larger.
Lucide draws with `stroke="currentColor"`: SVGO merges paths whose strokes overlap, which is visible
if the page sets a translucent color, so svgtidy does not.

## P0: Correctness and trust

Done: render regression tests, a real-world corpus, fuzzing, idempotency checks, a maintained XML
tokenizer, a check for a stale `pkg/`, and releases driven by `CHANGELOG.md`. What is left:

- **Text in the render tests.** The corpus has no font, so `<text>` is only covered by unit tests.
- **Exports from editors** (Inkscape, Illustrator, Figma, Sketch) in the corpus; so far it has icon
  sets and resvg's test suite.
- **Entities that contain elements** (`<!ENTITY r "<rect/>">`) are rejected; they could be expanded.

## P1: Smaller output

Done: transforms applied to path data, paths merged by default, arcs and shorthands in path data,
attributes of groups moved to an only child, multipass, and the missing SVGO plugins. What is left:

- **A real CSS engine** for `minifyStyles` and `inlineStyles`, such as
  [`lightningcss`](https://lightningcss.dev): combinators (`.a > .b`), `@media`, specificity
  and `!important`. Today any stylesheet that is not simple is left untouched. To weigh first: how
  much it adds to the size of the WASM file, for the few files that have such a stylesheet.
- **Compact arc flags** (`a5 5 0 0110 10`) as an option: shorter, but some older parsers can't
  read them.
- **Transforms of groups with several paths** could be applied to each of the paths.
- **Multipass speed**: a second pass takes as long as the first one, though it rarely finds much.

## P2: Developer experience

Done: a config file, presets, parameters and SVGO configurations; stdin, globs, `--check`,
`--dry-run`, `--in-place` and a size report in the CLI; statistics in the JS API; Rollup, esbuild,
Rspack and Next.js, and Vite in dev; a playground with plugin switches, a diff and links; documentation
of every plugin and a migration guide. What is left:

- **Install without Rust**: prebuilt binaries in the GitHub releases, and an `npx svgtidy` command.
- **A JSON schema** for `svgtidy.config.json`, for completion in editors.
- **The config file in JavaScript**: the bundler plugins only take options, not the file.

## P3: Project health

Done: a guide for contributors, templates, a code of conduct, benchmarks against SVGO
[for every release](docs/benchmarks.md), a render test of complete icon sets in CI, and a
[versioning policy](docs/versioning.md).

## 1.0

1.0 is a promise: the names and options in the [versioning policy](docs/versioning.md) stay, and svgtidy
can run on every build without anyone looking at the result. It is ready when:

- [x] The versioning policy is written down.
- [x] Every plugin is documented, with an example that is tested.
- [x] CI renders complete icon sets, and only known differences are allowed.
- [ ] That list, [`tests/known-differences.txt`](tests/known-differences.txt), is empty.
- [ ] The render tests cover text and exports from editors (P0).
- [ ] Every stylesheet is either understood or left alone, `@media` and combinators included, with render
      tests for both (P1).
- [ ] The names of plugins and options did not have to change for two minor versions in a row.
- [ ] There was no report of a rendering bug in the default preset for two months.
