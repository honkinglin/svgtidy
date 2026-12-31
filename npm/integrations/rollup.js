import { readFile } from 'node:fs/promises';
import { optimize } from 'svgtidy';
import { toDataUrl } from './data-url.js';

const SVG_RE = /\.svg$/i;

/**
 * Rollup (and Rolldown) plugin. Imports of .svg files give a data URL or the markup, and .svg
 * files that other plugins add to the output are optimized.
 *
 * @param {import('./rollup.js').SvgtidyRollupOptions} [options]
 */
export default function svgtidy({ as = 'url', ...options } = {}) {
    if (!['url', 'markup', false].includes(as)) {
        throw new Error(`svgtidy: as must be 'url', 'markup' or false, not ${JSON.stringify(as)}`);
    }
    // Mistakes in the options should not wait for the first image.
    optimize('<svg/>', options);

    return {
        name: 'svgtidy',

        async load(id) {
            if (as === false || !SVG_RE.test(id) || id.startsWith('\0')) return null;
            this.addWatchFile?.(id);
            const svg = optimize(await readFile(id, 'utf8'), options);
            const value = as === 'url' ? toDataUrl(svg) : svg;
            return { code: `export default ${JSON.stringify(value)};`, map: { mappings: '' } };
        },

        generateBundle(_, bundle) {
            for (const file of Object.values(bundle)) {
                if (file.type !== 'asset' || !SVG_RE.test(file.fileName)) continue;
                const { source } = file;
                const svg = typeof source === 'string' ? source : new TextDecoder().decode(source);
                file.source = optimize(svg, options);
            }
        },
    };
}
