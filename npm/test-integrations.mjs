// Runs the bundler integrations against the package in ../pkg and the plugins in this workspace.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.join(here, '../pkg');
// Inside of the workspace, so that the bundlers can be found, and "svgtidy" is this build.
const dir = fs.mkdtempSync(path.join(here, 'tmp-test-'));
const SVG = '<svg xmlns="http://www.w3.org/2000/svg"><title>t</title><rect width="9" height="9"/></svg>';
const OPTIMIZED = '<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0h9v9H0z"/></svg>';

try {
    fs.mkdirSync(path.join(dir, 'node_modules'));
    fs.symlinkSync(pkg, path.join(dir, 'node_modules/svgtidy'), 'junction');
    fs.writeFileSync(path.join(dir, 'package.json'), '{"type":"module"}');
    fs.writeFileSync(path.join(dir, 'a.svg'), SVG);
    fs.writeFileSync(path.join(dir, 'main.js'), "import a from './a.svg';\nexport default a;\n");
    fs.writeFileSync(path.join(dir, 'index.html'), '<img src="/a.svg">');
    const entry = path.join(dir, 'main.js');
    const load = async (code) => {
        const file = path.join(dir, `out-${Math.random()}.mjs`);
        fs.writeFileSync(file, code);
        return (await import(pathToFileURL(file).href)).default;
    };
    const decode = (url) => {
        assert.ok(url.startsWith('data:image/svg+xml'), url);
        const [head, data] = [url.slice(0, url.indexOf(',')), url.slice(url.indexOf(',') + 1)];
        const text = head.endsWith('base64') ? Buffer.from(data, 'base64').toString() : decodeURIComponent(data);
        return text.replace(/'/g, '"');
    };

    const { rollup } = await import('rollup');
    const rollupPlugin = (await import(pathToFileURL(path.join(pkg, 'rollup.js')).href)).default;
    const roll = async (plugins) => {
        const bundle = await rollup({ input: entry, plugins });
        return (await bundle.generate({ format: 'es' })).output;
    };
    assert.equal(decode(await load((await roll([rollupPlugin()]))[0].code)), OPTIMIZED);
    assert.equal(await load((await roll([rollupPlugin({ as: 'markup' })]))[0].code), OPTIMIZED);
    const emit = {
        name: 'emit',
        load(id) {
            if (!id.endsWith('.svg')) return null;
            this.emitFile({ type: 'asset', fileName: 'b.svg', source: Buffer.from(SVG) });
            return 'export default 1';
        },
    };
    const assets = await roll([rollupPlugin({ as: false }), emit]);
    assert.equal(assets.find((file) => file.fileName === 'b.svg').source, OPTIMIZED);
    assert.throws(() => rollupPlugin({ as: 'x' }), /as must be/);
    assert.throws(() => rollupPlugin({ precison: 1 }), /unknown option/);

    const esbuild = await import('esbuild');
    const esbuildPlugin = (await import(pathToFileURL(path.join(pkg, 'esbuild.js')).href)).default;
    const build = async (loader) => {
        const result = await esbuild.build({
            entryPoints: [entry],
            bundle: true,
            write: false,
            format: 'esm',
            outdir: dir,
            loader,
            plugins: [esbuildPlugin()],
        });
        return result.outputFiles;
    };
    assert.equal(decode(await load((await build())[0].text)), OPTIMIZED);
    assert.equal(await load((await build({ '.svg': 'text' }))[0].text), OPTIMIZED);
    const files = await build({ '.svg': 'file' });
    assert.equal(files.find((file) => file.path.endsWith('.svg')).text, OPTIMIZED);

    // The Vite plugin, built from its source, in dev mode and in a production build.
    const plugin = path.join(dir, 'vite-plugin.mjs');
    await esbuild.build({
        entryPoints: [path.join(here, 'vite-plugin-svgtidy/src/index.ts')],
        outfile: plugin,
        format: 'esm',
        platform: 'node',
    });
    const vitePlugin = (await import(pathToFileURL(plugin).href)).default;
    const vite = await import('vite');
    const serve = async (options, base, urls) => {
        const server = await vite.createServer({
            root: dir,
            base,
            configFile: false,
            logLevel: 'silent',
            optimizeDeps: { noDiscovery: true },
            server: { port: 0, host: '127.0.0.1', hmr: false, ws: false },
            plugins: [vitePlugin(options)],
        });
        try {
            await server.listen();
            // An import still gives the URL.
            const module = await server.transformRequest('/a.svg');
            assert.match(module.code, /export default ".*\/a\.svg"/);
            const { port } = server.httpServer.address();
            const responses = [];
            for (const url of urls) {
                // The next server may get the same port.
                const headers = { connection: 'close' };
                const response = await fetch(`http://127.0.0.1:${port}${url}`, { headers });
                responses.push([response.headers.get('content-type'), await response.text()]);
            }
            return responses;
        } finally {
            await server.close();
        }
    };
    fs.mkdirSync(path.join(dir, 'public'));
    fs.writeFileSync(path.join(dir, 'public/b.svg'), SVG);
    fs.writeFileSync(path.join(dir, '.secret.svg'), SVG);
    fs.writeFileSync(path.join(dir, 'broken.svg'), '<svg>');
    const [image, query, publicFile, escape, broken] = await serve({}, '/base/', [
        '/base/a.svg',
        '/base/a.svg?t=123',
        '/base/b.svg',
        '/base/%2e%2e/%2e%2e/logo.svg',
        '/base/broken.svg',
    ]);
    assert.deepEqual(image, ['image/svg+xml', OPTIMIZED]);
    assert.equal(query[1], OPTIMIZED);
    // Vite copies public files as they are, so dev must not show something else.
    assert.equal(publicFile[1], SVG);
    assert.ok(!escape[1].includes('<path'), 'files outside of the root are left to Vite');
    assert.equal(broken[1], '<svg>');
    const [unchanged] = await serve({ dev: false }, '/', ['/a.svg']);
    assert.equal(unchanged[1], SVG);

    const result = await vite.build({
        root: dir,
        configFile: false,
        logLevel: 'silent',
        plugins: [vitePlugin()],
        build: { write: false, rollupOptions: { input: entry, preserveEntrySignatures: 'strict' } },
    });
    const { output } = Array.isArray(result) ? result[0] : result;
    assert.equal(decode(await load(output.find((file) => file.type === 'chunk').code)), OPTIMIZED);
} finally {
    fs.rmSync(dir, { recursive: true, force: true });
}

console.log('✅ Rollup, esbuild and Vite integrations work.');
process.exit(0);
