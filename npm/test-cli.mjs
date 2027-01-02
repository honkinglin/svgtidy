// The command of the npm package has to do the same as the Rust program: runs tests/cli_test.rs for
// it, and compares what both make of the corpus, byte for byte.
//
//     node test-cli.mjs [directories...]
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const script = path.join(root, 'pkg', 'cli.js');
const directories = process.argv.slice(2).map((directory) => path.resolve(directory));
if (directories.length === 0) directories.push('test-cases', 'tests/corpus');

execFileSync('cargo', ['test', '--quiet', '--test', 'cli_test'], {
    cwd: root,
    env: { ...process.env, SVGTIDY_CLI: script },
    stdio: ['ignore', 'ignore', 'inherit'],
});

execFileSync('cargo', ['build', '--release', '--quiet'], { cwd: root, stdio: 'inherit' });
const executable = process.platform === 'win32' ? 'svgtidy.exe' : 'svgtidy';
const program = path.join(root, 'target', 'release', executable);

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'svgtidy-cli-'));
try {
    for (const directory of directories) {
        for (const preset of ['default', 'aggressive']) {
            const run = (name, command, args) => {
                const output = path.join(tmp, name);
                fs.rmSync(output, { recursive: true, force: true });
                const options = { cwd: root, encoding: 'utf8', maxBuffer: 1 << 30 };
                const all = [...args, directory, '-o', output, '--preset', preset, '--no-config'];
                const { status, stdout } = spawnSync(command, all, options);
                return { output, status, stdout };
            };
            const expected = run('rust', program, []);
            const actual = run('node', process.execPath, [script]);
            assert.equal(actual.status, expected.status);

            const files = fs.readdirSync(expected.output, { recursive: true });
            assert.ok(files.length > 0);
            assert.deepEqual(fs.readdirSync(actual.output, { recursive: true }), files);
            const isDifferent = (file) => {
                const [a, b] = [expected, actual].map(({ output }) => path.join(output, file));
                return fs.statSync(a).isFile() && !fs.readFileSync(a).equals(fs.readFileSync(b));
            };
            const different = files.filter(isDifferent);
            assert.deepEqual(different, [], `${different.length} files differ`);
            const lines = expected.stdout.split('\n');
            actual.stdout.split('\n').forEach((line, i) => assert.equal(line, lines[i]));
            console.log(`${directory}, ${preset}: ${files.length} files and directories are the same`);
        }
    }
} finally {
    fs.rmSync(tmp, { recursive: true, force: true });
}
console.log('✅ The npm command does the same as the Rust program.');
