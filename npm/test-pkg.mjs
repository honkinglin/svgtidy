// Checks the package in ../pkg the way Node users load it: through its exports map,
// from both ES modules and CommonJS, including the options.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';

const pkgDir = fileURLToPath(new URL('../pkg', import.meta.url));
const pkg = JSON.parse(fs.readFileSync(path.join(pkgDir, 'package.json'), 'utf8'));

// Every published entry point has to exist.
const targets = [...pkg.files, pkg.main, pkg.types, ...Object.values(pkg.exports['.'])];
for (const target of targets) {
    assert.ok(fs.existsSync(path.join(pkgDir, target)), `pkg/${target} is missing`);
}

// Link pkg into a temporary node_modules so that "svgtidy" resolves to this build, not to the
// version installed from npm.
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'svgtidy-pkg-'));
try {
    fs.mkdirSync(path.join(tmp, 'node_modules'));
    fs.symlinkSync(pkgDir, path.join(tmp, 'node_modules', 'svgtidy'), 'junction');
    const entry = path.join(tmp, 'entry.mjs');
    fs.writeFileSync(entry, "export { optimize, optimizeWithStats, plugins } from 'svgtidy';\n");

    const { optimize } = await import(pathToFileURL(entry).href);
    const required = createRequire(entry)('svgtidy');

    const svg = '<svg xmlns="http://www.w3.org/2000/svg"><title>t</title><rect x="1.23456" y="0" width="10" height="10"/></svg>';
    const output = optimize(svg);
    assert.match(output, /<path/);
    assert.doesNotMatch(output, /<rect/);
    assert.equal(required.optimize(svg), output);

    assert.match(optimize(svg, { disable: ['convertShapeToPath'] }), /<rect/);
    assert.match(optimize(svg, { precision: 1 }), /1\.2(?!\d)/);
    assert.throws(() => optimize(svg, { disable: ['noSuchPlugin'] }), /noSuchPlugin/);
    assert.throws(() => optimize(svg, { precison: 1 }), /unknown option: precison/);

    // Plugins with parameters.
    const named = '<svg><g id="logo" class="a" data-x="1"><path d="M0 0h9v9z"/></g><use href="#logo"/><rect class="b" width="9" height="9"/></svg>';
    const changed = optimize(named, {
        disable: ['cleanupIds'],
        prefixIds: 'x-',
        removeAttrs: ['data-*'],
        removeElementsByAttr: { class: ['b'] },
        addAttributesToSVGElement: { role: 'img' },
        addClassesToSVGElement: ['icon'],
    });
    assert.equal(changed, '<svg role="img" class="icon"><g class="x-a" id="x-logo"><path d="M0 0h9v9z"/></g><use href="#x-logo"/></svg>');
    assert.throws(() => optimize(svg, { prefixIds: 'a b' }), /prefixIds: not a valid prefix/);
    assert.throws(() => optimize(svg, { prefixIds: 1 }), /prefixIds must be a string/);
    assert.throws(() => optimize(svg, { removeElementsByAttr: { name: ['a'] } }), /only supports id and class/);
    assert.throws(() => optimize(svg, { addAttributesToSVGElement: { a: 1 } }), /must be a string/);

    assert.equal(optimize(svg, { pretty: false }), output);
    const pretty = optimize(svg, { pretty: true });
    assert.match(pretty, /\n +<path/);
    const text = '<text>ab<tspan>cd</tspan>ef</text>';
    assert.ok(optimize(`<svg>${text}</svg>`, { pretty: true }).includes(text));
    assert.throws(() => optimize(svg, { pretty: 'yes' }), /pretty must be a boolean/);

    // Statistics.
    const { optimizeWithStats, plugins } = await import(pathToFileURL(entry).href);
    const stats = optimizeWithStats(svg);
    assert.equal(stats.data, output);
    assert.equal(stats.inputSize, Buffer.byteLength(svg));
    assert.equal(stats.outputSize, Buffer.byteLength(output));
    assert.deepEqual(stats.plugins.filter((name) => /Title|Shape/.test(name)), ['removeTitle', 'convertShapeToPath']);
    assert.match(optimizeWithStats('<svg>é').error, /Unclosed element/);
    assert.equal(optimizeWithStats('<svg>é').outputSize, 7);
    assert.throws(() => optimizeWithStats('<svg>', { strict: true }), /invalid SVG/);
    assert.ok(plugins().some(({ name, enabledByDefault }) => name === 'removeXMLNS' && !enabledByDefault));
    assert.deepEqual(plugins().find(({ name }) => name === 'removeTitle').presets, ['default', 'aggressive']);
    assert.deepEqual(plugins().find(({ name }) => name === 'reusePaths').presets, ['aggressive']);

    // SVGO's configuration.
    assert.equal(optimize(svg, { plugins: ['removeTitle'] }), svg.replace('<title>t</title>', ''));
    assert.throws(() => optimize(svg, { plugins: [{ name: 'mine', fn() {} }] }), /unknown plugin\(s\): mine/);
    assert.throws(() => optimize(svg, () => {}), /options must be an object/);

    const invalid = '<svg><g></svg>';
    assert.equal(optimize(invalid), invalid);
    assert.throws(() => optimize(invalid, { strict: true }), /invalid SVG: .* at 1:/);
    assert.equal(optimize(svg, { strict: true }), output);
} finally {
    fs.rmSync(tmp, { recursive: true, force: true });
}

console.log('✅ pkg loads in Node (ESM and CommonJS) and options work.');
