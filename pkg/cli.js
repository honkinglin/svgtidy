#!/usr/bin/env node
// The command of the npm package. It does the same as the Rust program in src/main.rs, and
// tests/cli_test.rs runs for both. Plugins, presets and their parameters are handled in WASM.
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { CliConfig } from './node/svgtidy.js';
import { glob, hasWildcard, isDirectory, join, readDirectory } from './glob.js';

const CONFIG_FILE = 'svgtidy.config.json';

const HELP = `High-performance SVG optimizer written in Rust

Usage: svgtidy [OPTIONS] <INPUT>...

Arguments:
  <INPUT>...  Files, directories (searched for .svg files) or quoted glob patterns; \`-\` reads from stdin

Options:
  -o, --output <OUTPUT>             Output file, or directory if there can be several files. Without it, a single file is written to stdout
  -i, --in-place                    Overwrite the input files
      --check                       Write nothing, and exit with code 1 if a file is not optimized yet
      --dry-run                     Write nothing, only report the sizes
  -q, --quiet                       Report errors only
  -c, --config <FILE>               Configuration file [default: svgtidy.config.json in this directory or one above]
      --no-config                   Don't look for a configuration file
      --preset <PRESET>             Set of plugins to start from: safe, default or aggressive
  -p, --precision <PRECISION>       Set numeric precision [default: 3]
      --enable <ENABLE>             Enable specific plugins (comma-separated list)
      --disable <DISABLE>           Disable specific plugins (comma-separated list)
      --prefix-ids <PREFIX>         Put this in front of all ids and class names (prefixIds)
      --remove-attrs <PATTERN>      Remove attributes, as \`attribute\` or \`element:attribute\` with \`*\` as a wildcard (comma-separated list, removeAttrs)
      --remove-elements <SELECTOR>  Remove elements by \`#id\` or \`.class\` (comma-separated list, removeElementsByAttr)
      --add-attribute <NAME=VALUE>  Add an attribute to the root element, can be repeated (addAttributesToSVGElement)
      --add-class <CLASS>           Add classes to the root element (comma-separated list, addClassesToSVGElement)
      --pretty                      Pretty print output (disable minification)
  -h, --help                        Print help
  -V, --version                     Print version`;

/** How each option is shown in errors, and whether it is a list. */
const OPTIONS = {
    output: { type: 'string', short: 'o', value: 'OUTPUT' },
    'in-place': { type: 'boolean', short: 'i' },
    check: { type: 'boolean' },
    'dry-run': { type: 'boolean' },
    quiet: { type: 'boolean', short: 'q' },
    config: { type: 'string', short: 'c', value: 'FILE' },
    'no-config': { type: 'boolean' },
    preset: { type: 'string', value: 'PRESET' },
    precision: { type: 'string', short: 'p', value: 'PRECISION' },
    enable: { type: 'string', value: 'ENABLE', separator: ',' },
    disable: { type: 'string', value: 'DISABLE', separator: ',' },
    'prefix-ids': { type: 'string', value: 'PREFIX' },
    'remove-attrs': { type: 'string', value: 'PATTERN', separator: ',' },
    'remove-elements': { type: 'string', value: 'SELECTOR', separator: ',' },
    'add-attribute': { type: 'string', value: 'NAME=VALUE', isRepeatable: true },
    'add-class': { type: 'string', value: 'CLASS', separator: ',' },
    pretty: { type: 'boolean' },
    help: { type: 'boolean', short: 'h' },
    version: { type: 'boolean', short: 'V' },
};

const CONFLICTS = [
    ['in-place', 'output'],
    ['check', 'output'],
    ['check', 'in-place'],
    ['check', 'dry-run'],
    ['no-config', 'config'],
];

/** A mistake in the arguments. */
class UsageError extends Error {}

function optionName(name) {
    const { value } = OPTIONS[name];
    return `'--${name}${value ? ` <${value}>` : ''}'`;
}

function readArguments(args) {
    const options = Object.fromEntries(
        Object.entries(OPTIONS).map(([name, { type, short }]) => [name, { type, ...(short && { short }) }]),
    );
    // Mistakes are reported below, all in the same way.
    const { tokens } = parseArgs({ args, options, strict: false, allowPositionals: true, tokens: true });

    const values = { input: [] };
    for (const token of tokens) {
        if (token.kind === 'positional') values.input.push(token.value);
        if (token.kind !== 'option') continue;
        const { name, rawName } = token;
        const option = Object.hasOwn(OPTIONS, name) ? OPTIONS[name] : null;
        if (!option) throw new UsageError(`unexpected argument '${rawName}' found`);

        if (option.type === 'boolean') {
            if (token.value !== undefined) {
                throw new UsageError(`unexpected value '${token.value}' for '${rawName}' found; no more were expected`);
            }
            if (name === 'help' || name === 'version') return { [name]: true };
            if (values[name]) throw new UsageError(`the argument ${optionName(name)} cannot be used multiple times`);
            values[name] = true;
            continue;
        }

        let { value } = token;
        // `-p=2` is the same as `-p2` and `-p 2`.
        if (token.inlineValue && !rawName.startsWith('--')) value = value.replace(/^=/, '');
        if (value === undefined || (!token.inlineValue && /^-./.test(value))) {
            throw new UsageError(`a value is required for ${optionName(name)} but none was supplied`);
        }
        if (option.separator || option.isRepeatable) {
            (values[name] ??= []).push(...(option.separator ? value.split(option.separator) : [value]));
        } else if (values[name] !== undefined) {
            throw new UsageError(`the argument ${optionName(name)} cannot be used multiple times`);
        } else {
            values[name] = value;
        }
    }

    for (const [name, other] of CONFLICTS) {
        if (values[name] && values[other] !== undefined) {
            throw new UsageError(`the argument ${optionName(name)} cannot be used with ${optionName(other)}`);
        }
    }
    if (values.precision !== undefined) {
        const precision = /^\+?\d+$/.test(values.precision) ? Number(values.precision) : NaN;
        if (!(precision <= 255)) {
            throw new UsageError(
                `invalid value '${values.precision}' for ${optionName('precision')}: it has to be a number from 0 to 255`,
            );
        }
        values.precision = precision;
    }
    if (values.input.length === 0) {
        throw new UsageError('the following required arguments were not provided:\n  <INPUT>...');
    }
    return values;
}

/** The reason without the code and the path, which Node.js adds. */
function reason(error) {
    return error.message.replace(/^[A-Z]+: /, '').replace(/, \w+( '.*')?$/s, '');
}

function readText(file) {
    const buffer = fs.readFileSync(file);
    return { text: decode(buffer), size: buffer.length };
}

function decode(buffer) {
    try {
        return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(buffer);
    } catch {
        throw new Error('it is not valid UTF-8');
    }
}

/** Looks in the current directory and the ones above it. */
function findConfig() {
    for (let directory = process.cwd(); ; directory = path.dirname(directory)) {
        const file = path.join(directory, CONFIG_FILE);
        if (fs.statSync(file, { throwIfNoEntry: false })?.isFile()) return file;
        if (path.dirname(directory) === directory) return null;
    }
}

/** The configuration file with the command line on top. */
function buildConfig(args) {
    const file = args.config ?? (args['no-config'] ? null : findConfig());
    let config;
    try {
        config = new CliConfig(file === null ? undefined : readText(file).text);
    } catch (error) {
        throw new Error(`${file}: ${reason(error)}`);
    }
    config.apply(JSON.stringify(args, (name, value) => (name === 'input' ? undefined : value)));
    return config;
}

function optimize(text, config) {
    try {
        return config.optimize(text);
    } catch (error) {
        throw new Error(`Parse error: ${error.message}`);
    }
}

/** For sorting, and for finding the same file twice: `a//b` is `a/b`. */
function pathKey(file) {
    const { root } = path.parse(file);
    const parts = file.slice(root.length).split(path.sep === '\\' ? /[\\/]/ : '/');
    return [root, ...parts.filter((part, i) => part !== '' && (part !== '.' || (i === 0 && !root)))];
}

function comparePaths(a, b) {
    for (let i = 0; i < Math.min(a.length, b.length); i++) {
        if (a[i] !== b[i]) return Buffer.compare(Buffer.from(a[i]), Buffer.from(b[i]));
    }
    return a.length - b.length;
}

/** Finds all files. `mayBeSeveral` is false if there is exactly one, named as such. */
function findInputs(patterns) {
    const inputs = [];
    let mayBeSeveral = patterns.length > 1;
    const add = (file, relative) => inputs.push({ path: file, relative, key: pathKey(file) });
    for (const pattern of patterns) {
        if (isDirectory(pattern)) {
            mayBeSeveral = true;
            addDirectory(pattern, '', add);
        } else if (fs.existsSync(pattern) || !hasWildcard(pattern)) {
            add(pattern, path.basename(pattern));
        } else {
            mayBeSeveral = true;
            let found;
            try {
                found = glob(pattern);
            } catch (error) {
                throw new Error(`${pattern}: ${error.message}`);
            }
            if (found.files.length === 0) throw new Error(`No files match ${pattern}`);
            for (const file of found.files) add(file, path.relative(found.base, file));
        }
    }
    inputs.sort((a, b) => comparePaths(a.key, b.key));
    const isNew = ({ key }, i) => i === 0 || comparePaths(key, inputs[i - 1].key) !== 0;
    return { inputs: inputs.filter(isNew), mayBeSeveral };
}

function addDirectory(directory, relative, add) {
    for (const entry of readDirectory(directory)) {
        const file = join(directory, entry.name);
        const below = join(relative, entry.name);
        if (entry.isDirectory()) addDirectory(file, below, add);
        else if (entry.isFile() && path.extname(entry.name).toLowerCase() === '.svg') add(file, below);
    }
}

/** Optimizes one file and writes the result, if there is somewhere to write it to. */
function processFile(input, output, config) {
    let file;
    try {
        file = readText(input.path);
    } catch (error) {
        throw new Error(`Could not read it: ${reason(error)}`);
    }
    const result = optimize(file.text, config);
    // Many editors end files with a line break; that alone is no reason to change a file.
    const changed = file.text.trimEnd() !== result.trimEnd();
    if (output !== null && (changed || output !== input.path)) write(output, result);
    return { before: file.size, after: changed ? Buffer.byteLength(result) : file.size, changed };
}

function write(file, content) {
    const directory = path.dirname(file);
    try {
        fs.mkdirSync(directory, { recursive: true });
    } catch (error) {
        throw new Error(`Could not create ${directory}: ${reason(error)}`);
    }
    try {
        fs.writeFileSync(file, content);
    } catch (error) {
        throw new Error(`Could not write ${file}: ${reason(error)}`);
    }
}

function print(text) {
    process.stdout.write(text.endsWith('\n') ? text : `${text}\n`);
}

/** With one decimal. Rust rounds halves to the even digit: 0.25 to 0.2. */
function format(number) {
    const isQuarter = Math.abs(number) % 1 === 0.25;
    return isQuarter ? `${number < 0 ? '-' : ''}${Math.trunc(Math.abs(number))}.2` : number.toFixed(1);
}

function formatSizes(before, after) {
    const percent = before === 0 ? 0 : (after / before - 1) * 100;
    const sign = percent < 0 ? '' : '+';
    return `${formatSize(before)} -> ${formatSize(after)} (${sign}${format(percent)}%)`;
}

function formatSize(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1048576) return `${format(bytes / 1024)} KB`;
    return `${format(bytes / 1048576)} MB`;
}

/** Returns whether everything went well. */
async function run(args) {
    const config = buildConfig(args);
    if (args.input.includes('-')) return runStdin(args, config);

    const { inputs, mayBeSeveral } = findInputs(args.input);
    const writes = !args.check && !args['dry-run'];
    if (writes && !args['in-place'] && args.output === undefined) {
        if (mayBeSeveral) {
            throw new Error(
                'several files need an output directory (-o <DIR>), or --in-place to overwrite them',
            );
        }
        const file = inputs[0].path;
        let text;
        try {
            ({ text } = readText(file));
        } catch (error) {
            throw new Error(`Could not read ${file}: ${reason(error)}`);
        }
        try {
            print(optimize(text, config));
        } catch (error) {
            throw new Error(`${file}: ${error.message}`);
        }
        return true;
    }

    const outputs = outputPaths(args, inputs, mayBeSeveral);
    const results = inputs.map((input, i) => {
        try {
            return processFile(input, writes ? outputs[i] : null, config);
        } catch (error) {
            return { error };
        }
    });
    return report(args, inputs, results);
}

async function runStdin(args, config) {
    if (args.input.length > 1 || args['in-place']) {
        throw new Error("stdin (-) can't be used with other files or --in-place");
    }
    const chunks = [];
    for await (const chunk of process.stdin) chunks.push(chunk);
    const buffer = Buffer.concat(chunks);
    let text;
    try {
        text = decode(buffer);
    } catch (error) {
        throw new Error(`Could not read stdin: ${error.message}`);
    }
    let result;
    try {
        result = optimize(text, config);
    } catch (error) {
        throw new Error(`stdin: ${error.message}`);
    }
    if (args.check || args['dry-run']) {
        if (!args.quiet) print(`stdin: ${formatSizes(buffer.length, Buffer.byteLength(result))}`);
        return !args.check || text.trimEnd() === result.trimEnd();
    }
    if (args.output === undefined) print(result);
    else write(args.output, result);
    return true;
}

/** Where to write each file, if anywhere. */
function outputPaths(args, inputs, mayBeSeveral) {
    const { output } = args;
    if (args['in-place']) return inputs.map((input) => input.path);
    if (output === undefined) return inputs.map(() => null);
    if (!mayBeSeveral && !isDirectory(output)) return [output];

    const sources = new Map();
    for (const { path: file, relative } of inputs) {
        if (sources.has(relative)) {
            const other = sources.get(relative);
            throw new Error(`${other} and ${file} would both be written to ${join(output, relative)}`);
        }
        sources.set(relative, file);
    }
    return inputs.map(({ relative }) => join(output, relative));
}

function report(args, inputs, results) {
    let [before, after, failed, changed] = [0, 0, 0, 0];
    let lines = '';
    results.forEach((result, i) => {
        const file = inputs[i].path;
        if (result.error) {
            failed++;
            console.error(`Error: ${file}: ${result.error.message}`);
            return;
        }
        before += result.before;
        after += result.after;
        changed += Number(result.changed);
        // For --check only the files to look at.
        if (result.changed || !args.check) {
            lines += `${file}: ${formatSizes(result.before, result.after)}\n`;
        }
    });

    if (!args.quiet) {
        const files = (n) => `${n} file${n === 1 ? '' : 's'}`;
        let summary = args.check
            ? `${files(results.length)} checked, ${changed} not optimized`
            : `${files(results.length - failed)}${args['dry-run'] ? ' (dry run)' : ''}: ${formatSizes(before, after)}`;
        if (failed > 0) summary += `, ${failed} failed`;
        // One file has said it all, unless something is to be explained.
        if (results.length !== 1 || args.check || args['dry-run']) lines += summary;
        if (lines !== '') print(lines);
    }
    return failed === 0 && (!args.check || changed === 0);
}

async function main() {
    const args = readArguments(process.argv.slice(2));
    if (args.help) {
        print(HELP);
    } else if (args.version) {
        const pkg = fs.readFileSync(new URL('./package.json', import.meta.url), 'utf8');
        print(`svgtidy ${JSON.parse(pkg).version}`);
    } else if (!(await run(args))) {
        process.exitCode = 1;
    }
}

// The reader has seen enough, as in `svgtidy a.svg | head -c 10`.
process.stdout.on('error', (error) => {
    if (error.code !== 'EPIPE') throw error;
});

main().catch((error) => {
    if (error instanceof UsageError) {
        console.error(
            `error: ${error.message}\n\nUsage: svgtidy [OPTIONS] <INPUT>...\n\nFor more information, try '--help'.`,
        );
        process.exitCode = 2;
    } else {
        console.error(`Error: ${error.message}`);
        process.exitCode = 1;
    }
});
