import type { OptimizeOptions } from './svgtidy.js';

export interface SvgtidyEsbuildPlugin {
  name: string;
  setup(build: any): void;
}

/** esbuild plugin. The loader that is set for `.svg` decides what an import gives. */
export default function svgtidy(options?: OptimizeOptions): SvgtidyEsbuildPlugin;
