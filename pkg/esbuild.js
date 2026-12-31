import { readFile } from 'node:fs/promises';
import { optimize } from 'svgtidy';

/**
 * esbuild plugin. Optimizes .svg files, which are then handled by the loader that is set for
 * `.svg`, such as `file`, `text` or `dataurl` (used if there is none).
 *
 * @param {import('./svgtidy.js').OptimizeOptions} [options]
 */
export default function svgtidy(options = {}) {
    // Mistakes in the options should not wait for the first image.
    optimize('<svg/>', options);

    return {
        name: 'svgtidy',
        setup(build) {
            const loader = build.initialOptions.loader?.['.svg'] ?? 'dataurl';
            build.onLoad({ filter: /\.svg$/i, namespace: 'file' }, async ({ path }) => ({
                contents: optimize(await readFile(path, 'utf8'), options),
                loader,
            }));
        },
    };
}
