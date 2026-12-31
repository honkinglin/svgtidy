# Render test corpus

`tests/render_test.rs` renders every SVG here before and after optimizing and compares the
pixels. Files are unmodified copies, each set under its own license (see `LICENSE` in the
directory):

| Directory | Source | License |
| :--- | :--- | :--- |
| `lucide` | [lucide-static](https://www.npmjs.com/package/lucide-static) | ISC |
| `material-symbols` | [@material-symbols/svg-400](https://www.npmjs.com/package/@material-symbols/svg-400) | Apache-2.0 |
| `resvg` | [resvg's test suite](https://github.com/linebender/resvg/tree/main/crates/resvg/tests/tests) | MIT |
| `simple-icons` | [simple-icons](https://www.npmjs.com/package/simple-icons) | CC0-1.0 |
| `tabler` | [@tabler/icons](https://www.npmjs.com/package/@tabler/icons) | MIT |

The sets are samples: files that an earlier version of svgtidy got wrong, plus an even selection
of the rest. To test a complete icon set, or your own SVGs, point `SVGTIDY_CORPUS` at it:

```bash
SVGTIDY_CORPUS=path/to/icons cargo test --release --test render_test
```

No font is included, so `<text>` is not rendered unless `SVGTIDY_FONTS` names a directory of
fonts.

When you add a file, check that its license allows redistributing it.
