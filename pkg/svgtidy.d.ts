/* tslint:disable */
/* eslint-disable */

export interface OptimizeOptions {
    /** Numeric precision (number of decimal places). Defaults to 3. */
    precision?: number;
    /** Plugins to turn on, including ones that are off by default (e.g. "mergePaths"). */
    enable?: string[];
    /** Plugins to turn off (e.g. "removeTitle"). */
    disable?: string[];
    /** Indent the output instead of writing it on one line. Defaults to false. */
    pretty?: boolean;
    /**
     * Throw if the input is not a valid SVG document, with the reason and its position, instead of
     * returning it unchanged. Defaults to false.
     */
    strict?: boolean;
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged, unless
 * `strict` is set. Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;
