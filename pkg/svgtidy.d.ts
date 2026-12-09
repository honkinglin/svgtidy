/* tslint:disable */
/* eslint-disable */

export interface OptimizeOptions {
    /** Numeric precision (number of decimal places). Defaults to 3. */
    precision?: number;
    /** Plugins to turn on, including ones that are off by default (e.g. "mergePaths"). */
    enable?: string[];
    /** Plugins to turn off (e.g. "removeTitle"). */
    disable?: string[];
}

/**
 * Optimizes an SVG string. If the input is not valid XML it is returned unchanged.
 * Throws if the options are invalid (for example an unknown plugin name).
 */
export function optimize(svg: string, options?: OptimizeOptions): string;
