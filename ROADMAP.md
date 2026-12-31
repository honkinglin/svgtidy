# svgtidy Roadmap

svgtidy aims to be the SVG optimizer you can trust to run on every build: **as small as SVGO
or smaller, much faster, and never changing how an SVG renders.** This roadmap lists what is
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
