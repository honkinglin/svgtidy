import type { OptimizeOptions } from './svgtidy.js';

export interface SvgtidyRollupOptions extends OptimizeOptions {
  /**
   * What `import image from './image.svg'` gives: a data URL (`url`, the default) or the SVG as a
   * string (`markup`). With `false` another plugin handles imports, and only the .svg files in the
   * output are optimized.
   */
  as?: 'url' | 'markup' | false;
}

export interface SvgtidyRollupPlugin {
  name: string;
  load(this: any, id: string): Promise<{ code: string; map: { mappings: '' } } | null>;
  generateBundle(this: any, options: any, bundle: any): void;
}

/** Rollup (and Rolldown) plugin. */
export default function svgtidy(options?: SvgtidyRollupOptions): SvgtidyRollupPlugin;
