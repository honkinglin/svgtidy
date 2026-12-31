// Compares the size and the speed of svgtidy with SVGO, on samples of complete icon sets.
//
//   node run.mjs [--bin <svgtidy>] [--base <svgtidy>] [--summary <file>] [--record <version>]
//
// --bin      the program to measure, target/release/svgtidy by default
// --base     an older build to compare with; fails if a set got larger by more than 0.5%
// --summary  appends the tables to this file as Markdown
// --record   adds the results to history.json and updates docs/benchmarks.md
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { optimize as svgo, VERSION as SVGO_VERSION } from 'svgo';

const SETS = {
    Tabler: '@tabler/icons/icons',
    Lucide: 'lucide-static/icons',
    'Material Symbols': '@material-symbols/svg-400',
    'Simple Icons': 'simple-icons/icons',
    Twemoji: '@twemoji/svg',
    Devicon: 'devicon/icons',
    OpenMoji: 'openmoji/color/svg',
};
const FILES_PER_SET = 300;
const RUNS = 7;
/** More than this is an error, in percent. */
const MAX_GROWTH = 0.5;

const here = path.dirname(fileURLToPath(import.meta.url));
const { values: args } = parseArgs({
    options: {
        bin: { type: 'string', default: path.join(here, '../target/release/svgtidy') },
        base: { type: 'string' },
        summary: { type: 'string' },
        record: { type: 'string' },
    },
});

function findSvgs(directory) {
    const entries = fs.readdirSync(directory, { withFileTypes: true, recursive: true });
    return entries
        .filter((entry) => entry.isFile() && entry.name.endsWith('.svg'))
        .map((entry) => path.join(entry.parentPath, entry.name))
        .sort();
}

/** An even selection, the same every time. */
function sample(files) {
    const count = Math.min(FILES_PER_SET, files.length);
    return Array.from({ length: count }, (_, i) => files[Math.floor((i * files.length) / count)]);
}

function median(values) {
    return values.sort((a, b) => a - b)[Math.floor(values.length / 2)];
}

function milliseconds(run) {
    const start = performance.now();
    run();
    return performance.now() - start;
}

const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'svgtidy-benchmark-'));
process.on('exit', () => fs.rmSync(temporary, { recursive: true, force: true }));

const input = path.join(temporary, 'in');
const sets = Object.entries(SETS).map(([name, directory]) => {
    const directoryOfSet = path.join(input, name);
    fs.mkdirSync(directoryOfSet, { recursive: true });
    const files = [];
    for (const [i, file] of sample(findSvgs(path.join(here, 'node_modules', directory))).entries()) {
        const text = fs.readFileSync(file, 'utf8');
        let svgoSize;
        try {
            svgoSize = Buffer.byteLength(svgo(text).data);
        } catch {
            continue; // Without a result of SVGO there is nothing to compare with.
        }
        const copy = path.join(name, `${i}.svg`);
        fs.writeFileSync(path.join(input, copy), text);
        files.push({ copy, text, svgoSize });
    }
    return { name, files };
});
const allFiles = sets.flatMap((set) => set.files);
const sum = (numbers) => numbers.reduce((a, b) => a + b, 0);

/** With one thread, since SVGO has one, too. Both read and write all files. */
function runSvgtidy(bin, output) {
    execFileSync(bin, [input, '-o', output], {
        stdio: ['ignore', 'ignore', 'inherit'],
        env: { ...process.env, RAYON_NUM_THREADS: '1' },
    });
}

function runSvgo(options, output) {
    for (const { copy } of allFiles) {
        const text = fs.readFileSync(path.join(input, copy), 'utf8');
        const file = path.join(output, copy);
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.writeFileSync(file, svgo(text, options).data);
    }
}

function sizes(bin, output) {
    runSvgtidy(bin, output);
    return Object.fromEntries(
        sets.map(({ name, files }) => [
            name,
            sum(files.map(({ copy }) => fs.statSync(path.join(output, copy)).size)),
        ]),
    );
}

const outputs = { head: path.join(temporary, 'head'), base: path.join(temporary, 'base') };
const size = {
    input: Object.fromEntries(
        sets.map(({ name, files }) => [name, sum(files.map((f) => Buffer.byteLength(f.text)))]),
    ),
    svgo: Object.fromEntries(
        sets.map(({ name, files }) => [name, sum(files.map((f) => f.svgoSize))]),
    ),
    head: sizes(args.bin, outputs.head),
    base: args.base && sizes(args.base, outputs.base),
};

// In turns, so that a busy moment of the machine does not hit only one of them.
const times = { head: [], base: [], svgo: [], multipass: [] };
for (let i = 0; i < RUNS; i++) {
    times.head.push(milliseconds(() => runSvgtidy(args.bin, outputs.head)));
    if (args.base) times.base.push(milliseconds(() => runSvgtidy(args.base, outputs.base)));
    // Slow enough to be measured well with fewer runs. The sizes above were the warm-up.
    if (i % 2 === 0) {
        times.svgo.push(milliseconds(() => runSvgo({}, path.join(temporary, 'svgo'))));
        const options = { multipass: true };
        times.multipass.push(milliseconds(() => runSvgo(options, path.join(temporary, 'svgo'))));
    }
}
const time = Object.fromEntries(
    Object.entries(times).map(([name, values]) => [name, values.length ? median(values) : null]),
);

const total = (sizesOfSets) => sum(Object.values(sizesOfSets));
const change = (now, before) => (now / before - 1) * 100;
const percent = (value) => `${value > 0 ? '+' : ''}${value.toFixed(1)}%`.replace(/^[+-]0\.0%$/, '0.0%');
const table = (header, rows) =>
    [header, header.map((_, i) => (i ? '---:' : ':---')), ...rows]
        .map((cells) => `| ${cells.join(' | ')} |`)
        .join('\n');

const names = [...Object.keys(SETS), 'Total'];
const get = (sizesOfSets, name) => (name === 'Total' ? total(sizesOfSets) : sizesOfSets[name]);
const report = [
    `## svgtidy compared with SVGO ${SVGO_VERSION}`,
    '',
    table(
        ['Bytes', 'Input', 'SVGO', 'svgtidy', 'vs SVGO', ...(size.base ? ['vs base'] : [])],
        names.map((name) => {
            const head = get(size.head, name);
            return [
                name,
                get(size.input, name),
                get(size.svgo, name),
                head,
                percent(change(head, get(size.svgo, name))),
                ...(size.base ? [percent(change(head, get(size.base, name)))] : []),
            ];
        }),
    ),
    '',
    table(
        [`${allFiles.length} files, one thread`, 'Time', 'Compared with svgtidy'],
        [
            ['svgtidy', time.head],
            ...(args.base ? [['svgtidy, base', time.base]] : []),
            ['SVGO', time.svgo],
            ['SVGO, multipass', time.multipass],
        ].map(([name, ms]) => [name, `${ms.toFixed(0)} ms`, `${(ms / time.head).toFixed(2)}x`]),
    ),
    '',
].join('\n');
console.log(report);
if (args.summary) fs.appendFileSync(args.summary, report);

if (args.record) record(args.record);

if (size.base) {
    const larger = names.filter((n) => change(get(size.head, n), get(size.base, n)) > MAX_GROWTH);
    if (larger.length > 0) {
        console.error(`The output got more than ${MAX_GROWTH}% larger: ${larger.join(', ')}`);
        process.exitCode = 1;
    }
}

function record(version) {
    const file = path.join(here, 'history.json');
    const history = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : [];
    const entry = {
        version,
        svgo: SVGO_VERSION,
        cpu: os.cpus()[0].model,
        // Compared with SVGO: size in percent, and how many times as fast.
        size: Object.fromEntries(
            names.map((n) => [n, +change(get(size.head, n), get(size.svgo, n)).toFixed(2)]),
        ),
        speed: {
            svgo: +(time.svgo / time.head).toFixed(2),
            multipass: +(time.multipass / time.head).toFixed(2),
        },
    };
    const updated = [...history.filter((other) => other.version !== version), entry];
    updated.sort((a, b) => b.version.localeCompare(a.version, 'en', { numeric: true }));
    fs.writeFileSync(file, JSON.stringify(updated, null, 2) + '\n');

    const cpus = [...new Set(updated.map((e) => `${e.cpu} with SVGO ${e.svgo}`))].join('; ');
    const docs = `# Benchmarks

<!-- Written by benchmarks/run.mjs --record, see CONTRIBUTING.md. -->

Every release, compared with SVGO's default preset on ${FILES_PER_SET} files of each icon set.
Measured on: ${cpus}.

## Size

Negative numbers mean that the output of svgtidy is smaller.

${table(
    ['Version', ...names],
    updated.map((e) => [e.version, ...names.map((n) => percent(e.size[n]))]),
)}

## Speed

How many times as fast as SVGO the command line program is, with a single thread. It uses all
cores unless told otherwise, so with many files the difference is larger. svgtidy repeats its plugins
since 0.3.0, as SVGO does with \`multipass\`.

${table(
    ['Version', 'SVGO', 'SVGO with `multipass`'],
    updated.map((e) => [e.version, `${e.speed.svgo}x`, `${e.speed.multipass}x`]),
)}
`;
    fs.writeFileSync(path.join(here, '../docs/benchmarks.md'), docs);
}
