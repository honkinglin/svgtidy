# Versioning

svgtidy follows [Semantic Versioning](https://semver.org). Before 1.0, a new minor version (0.x) may
break what is listed here, and the changelog says how to adapt. From 1.0 on, only major versions may.

## What stays the same

- **The rendering.** An SVG looks the same before and after optimizing, in every version. A
  difference is a bug, whatever the version. The exceptions are what plugins that are off by default,
  and the `aggressive` preset, [say about themselves](plugins.md).
- **Command line**: options, exit codes, and what goes to stdout without `--quiet`, except for the
  wording of the reports.
- **Configuration**: the names and meanings of options, plugins and presets, in
  `svgtidy.config.json` and in JavaScript.
- **JavaScript**: the exports of `svgtidy`, `svgtidy/rollup`, `svgtidy/esbuild`,
  `vite-plugin-svgtidy` and `svgtidy-loader`, and their types.
- **Rust**: the functions `optimize*` in the root of the crate and the module `config`. The other
  modules are public for tests and tools, and can change in any version.

## What can change in any version

- **The bytes of the output.** They get smaller, so don't compare them with a stored copy across
  versions. With `--check` in CI, use a fixed version of svgtidy.
- **Which plugins a preset runs**, in minor versions, as long as the rule about rendering holds. To
  have full control, list the `plugins`.
- **Error messages**, and accepting something that was an error before.

## Deprecation

From 1.0 on, an option or plugin that is going to be removed or renamed keeps working until the next
major version. The changelog announces it.

The plugins for Vite and webpack have versions of their own. A new major version of svgtidy means a new
major version of them.
