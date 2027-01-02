// Finds files by patterns, like the `glob` crate that the Rust program uses: `*`, `?`, `[a-z]`,
// `[!a]` and `**` for any number of directories. Node.js has this only since version 22.
import fs from 'node:fs';
import path from 'node:path';

const SEPARATORS = path.sep === '\\' ? /[\\/]+/ : /\/+/;

export const hasWildcard = (text) => /[*?[]/.test(text);

/** The files and directories in a directory; none if it can't be read. */
export function readDirectory(directory) {
    try {
        return fs.readdirSync(directory || '.', { withFileTypes: true });
    } catch {
        return [];
    }
}

export function isDirectory(file) {
    return fs.statSync(file, { throwIfNoEntry: false })?.isDirectory() ?? false;
}

/** Like the strings are joined in Rust: nothing is normalized. */
export function join(directory, name) {
    const isComplete = directory === '' || SEPARATORS.test(directory.at(-1));
    return isComplete ? directory + name : directory + path.sep + name;
}

/** A pattern for one file or directory name as a regular expression. */
function toRegExp(pattern) {
    let source = '';
    for (let i = 0; i < pattern.length; i++) {
        const char = pattern[i];
        if (char === '*') {
            source += '.*';
        } else if (char === '?') {
            source += '.';
        } else if (char === '[') {
            const isNegated = pattern[i + 1] === '!';
            const start = i + (isNegated ? 2 : 1);
            // A `]` at the start is one of the characters.
            const end = pattern.indexOf(']', start + 1);
            if (end < 0) throw new Error('invalid range pattern');
            const characters = pattern.slice(start, end).replace(/[\\\]^[]/g, '\\$&');
            source += `[${isNegated ? '^' : ''}${characters}]`;
            i = end;
        } else {
            source += char.replace(/[\\^$.|+(){}\]]/g, '\\$&');
        }
    }
    return new RegExp(`^${source}$`, 'su');
}

/**
 * Returns the paths that match, and the directory in front of the first wildcard.
 *
 * @param {string} pattern
 * @returns {{ base: string, files: string[] }}
 */
export function glob(pattern) {
    const root = path.parse(pattern).root;
    const parts = pattern.slice(root.length).split(SEPARATORS).filter((part) => part && part !== '.');
    const first = parts.findIndex(hasWildcard);
    const base = parts.slice(0, first).reduce(join, root);

    const matchers = parts.slice(first).map((part) => {
        if (part === '**') return null;
        if (part.includes('**')) {
            throw new Error('recursive wildcards must form a single path component');
        }
        return hasWildcard(part) ? toRegExp(part) : part;
    });

    const files = new Set();
    const visited = new Set();
    const visit = (directory, index) => {
        // `**/**` would come along here many times.
        const key = `${index}:${directory}`;
        if (visited.has(key)) return;
        visited.add(key);

        const matcher = matchers[index];
        const isLast = index === matchers.length - 1;
        if (matcher === null) {
            if (!isLast) visit(directory, index + 1);
            for (const entry of readDirectory(directory)) {
                // Not through links, which can lead in circles.
                if (entry.isDirectory()) visit(join(directory, entry.name), index);
                else if (isLast) files.add(join(directory, entry.name));
            }
            return;
        }
        const names =
            typeof matcher === 'string'
                ? [matcher]
                : readDirectory(directory)
                      .map(({ name }) => name)
                      .filter((name) => matcher.test(name));
        for (const name of names) {
            const file = join(directory, name);
            if (!isLast) {
                if (isDirectory(file)) visit(file, index + 1);
            } else if (fs.existsSync(file) && !isDirectory(file)) {
                files.add(file);
            }
        }
    };
    visit(base, 0);
    return { base, files: [...files] };
}
