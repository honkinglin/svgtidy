/* tslint:disable */
/* eslint-disable */

export interface OptimizeOptions {
    /**
     * - `safe` keeps all elements, ids, titles and descriptions, for images that scripts or styles
     *   work with.
     * - `default` is what runs without any options.
     * - `aggressive` adds plugins whose output needs a current browser, and rounds to 2 decimals.
     */
    preset?: 'safe' | 'default' | 'aggressive';
    /** Numeric precision (number of decimal places). Defaults to 3. */
    precision?: number;
    /** Plugins to turn on that are off by default (e.g. "removeDimensions"). */
    enable?: string[];
    /** Plugins to turn off (e.g. "removeTitle"). */
    disable?: string[];
    /** Which ids to keep: these, or the ones that start with one of the prefixes. */
    cleanupIds?: CleanupIdsParams;
    /** Put this in front of all ids and class names, to inline several SVGs in one page. */
    prefixIds?: string;
    /**
     * Attributes to remove, as `attribute` or `element:attribute`. `*` stands for any characters,
     * as in `data-*`.
     */
    removeAttrs?: string[];
    /** Remove elements with one of these ids or classes. */
    removeElementsByAttr?: { id?: string | string[]; class?: string | string[] };
    /** Attributes to add to the root element, unless it has them already. */
    addAttributesToSVGElement?: Record<string, string>;
    /** Classes to add to the root element. */
    addClassesToSVGElement?: string[];
    /** Run the plugins until the output stops getting smaller. Defaults to true. */
    multipass?: boolean;
    /** Indent the output instead of writing it on one line. Defaults to false. */
    pretty?: boolean;
    /**
     * Throw if the input is not a valid SVG document, with the reason and its position, instead of
     * returning it unchanged. Defaults to false.
     */
    strict?: boolean;
    /**
     * Plugins as in the configuration of SVGO: only the ones in the list run. Not together with
     * `preset`.
     */
    plugins?: SvgoPlugin[];
    /** SVGO's name for `precision`. */
    floatPrecision?: number;
    /** SVGO's way to set `pretty`. */
    js2svg?: { pretty?: boolean };
}

export interface CleanupIdsParams {
    /** Remove ids that nothing refers to. Defaults to true. */
    remove?: boolean;
    /** Shorten the other ids. Defaults to true. */
    minify?: boolean;
    preserve?: string | string[];
    preservePrefixes?: string | string[];
}

export type SvgoPlugin = string | { name: string; params?: Record<string, any> };

export interface OptimizeResult {
    /** The optimized SVG. */
    data: string;
    /** Size of the input in bytes, as UTF-8. */
    inputSize: number;
    /** Size of `data` in bytes, as UTF-8. */
    outputSize: number;
    /** Names of the plugins that changed something. */
    plugins: string[];
    /** Why the input is returned unchanged, if it is not a valid SVG. */
    error?: string;
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged, unless
 * `strict` is set. Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;

/** Like `optimize`, but also tells what it did. This is slower. */
export function optimizeWithStats(svg: string, options?: OptimizeOptions): OptimizeResult;

export interface PluginInfo {
    name: string;
    enabledByDefault: boolean;
    /** The presets that run it. */
    presets: ('safe' | 'default' | 'aggressive')[];
}

/** All plugins that `enable` and `disable` accept. */
export function plugins(): PluginInfo[];
