# Render test corpus

`tests/render_test.rs` renders every SVG here before and after optimizing and compares the
pixels. Files are unmodified copies, each set under its own license (see `LICENSE` in the
directory):

| Directory | Source | License |
| :--- | :--- | :--- |
| `figma/fluentui-emoji` | [Fluent Emoji](https://github.com/microsoft/fluentui-emoji), exported from Figma | MIT |
| `illustrator/noto-emoji` | [Noto Emoji](https://github.com/googlefonts/noto-emoji), exported from Adobe Illustrator | OFL-1.1 |
| `inkscape/kubernetes` | [Kubernetes icons](https://github.com/kubernetes/community/tree/main/icons), made with Inkscape | Apache-2.0 |
| `lucide` | [lucide-static](https://www.npmjs.com/package/lucide-static) | ISC |
| `material-symbols` | [@material-symbols/svg-400](https://www.npmjs.com/package/@material-symbols/svg-400) | Apache-2.0 |
| `resvg` | [resvg's test suite](https://github.com/linebender/resvg/tree/main/crates/resvg/tests/tests) | MIT |
| `simple-icons` | [simple-icons](https://www.npmjs.com/package/simple-icons) | CC0-1.0 |
| `sketch/dimensions` | [dimensions](https://github.com/mrflix/dimensions), like the others below exported from Sketch | MIT |
| `sketch/dreamsnap` | [dreamsnap](https://github.com/xmartlabs/dreamsnap) | MIT |
| `sketch/Leaflet.Clipper` | [Leaflet.Clipper](https://github.com/willfarrell/Leaflet.Clipper) | MIT |
| `sketch/plum` | [plum](https://github.com/plumphp/plum) | MIT |
| `sketch/securelogin` | [securelogin](https://github.com/sakurity/securelogin) | MIT |
| `tabler` | [@tabler/icons](https://www.npmjs.com/package/@tabler/icons) | MIT |

The sets are samples: files that an earlier version of svgtidy got wrong, plus an even selection
of the rest. To test a complete icon set, or your own SVGs, point `SVGTIDY_CORPUS` at it:

```bash
SVGTIDY_CORPUS=path/to/icons cargo test --release --test render_test
```

Text is rendered with the fonts in `tests/fonts`: Noto Sans Regular, Bold and Italic (OFL-1.1, from
resvg's tests), with only the characters that the files here use. After adding a file with other
characters, make them again from the complete fonts:

```bash
pyftsubset NotoSans-Regular.ttf --text-file=characters.txt --layout-features='*' \
  --output-file=tests/fonts/NotoSans-Regular.subset.ttf
```

`SVGTIDY_FONTS` can name a directory with more fonts.

When you add a file, check that its license allows redistributing it.
