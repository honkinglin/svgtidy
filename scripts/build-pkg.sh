#!/usr/bin/env sh

set -eu

# Bundler build (browsers, Vite/webpack app code) at pkg/, plus a Node.js build at pkg/node/
# so that Node (e.g. the Vite plugin and webpack loader) can load the package without
# experimental WASM module support.
wasm-pack build --target bundler --out-dir pkg
wasm-pack build --target nodejs --out-dir pkg/node --no-pack

# wasm-pack writes .gitignore files that would hide pkg/ from git; pkg is committed.
rm -f pkg/.gitignore pkg/node/.gitignore

# Bundler plugins, as svgtidy/rollup and svgtidy/esbuild.
cp npm/integrations/*.js npm/integrations/*.d.ts pkg/

# The command, for npx svgtidy.
cp npm/cli/cli.js npm/cli/glob.js pkg/
chmod +x pkg/cli.js

# The package root is "type": "module"; the Node build is CommonJS.
printf '{\n  "type": "commonjs"\n}\n' > pkg/node/package.json

node -e '
const fs = require("fs");
const file = "pkg/package.json";
const pkg = JSON.parse(fs.readFileSync(file, "utf8"));
const integrations = ["rollup", "esbuild"];
pkg.files = [...new Set([
  ...(pkg.files || []),
  "node/",
  "data-url.js",
  "cli.js",
  "glob.js",
  ...integrations.flatMap((name) => [`${name}.js`, `${name}.d.ts`]),
])];
pkg.bin = { svgtidy: "cli.js" };
pkg.exports = {
  ".": {
    types: "./svgtidy.d.ts",
    node: "./node/svgtidy.js",
    default: "./svgtidy.js"
  },
  ...Object.fromEntries(integrations.map((name) => [
    `./${name}`,
    { types: `./${name}.d.ts`, default: `./${name}.js` },
  ])),
  "./package.json": "./package.json"
};
fs.writeFileSync(file, JSON.stringify(pkg, null, 2) + "\n");
'

./scripts/pkg-source-hash.sh > pkg/source-hash
