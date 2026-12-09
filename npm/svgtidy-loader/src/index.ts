import type { OptimizeOptions } from 'svgtidy';

export interface SvgtidyLoaderOptions extends OptimizeOptions {}

// Minimal webpack loader context type
interface LoaderContext {
  async: () => (err: Error | null, result?: string) => void;
  getOptions: () => SvgtidyLoaderOptions;
  resourcePath: string;
}

export default async function svgtidyLoader(this: LoaderContext, source: string) {
  const callback = this.async();

  try {
    const { optimize } = await import('svgtidy');
    const options = this.getOptions() || {};
    callback(null, optimize(source, options));
  } catch (err: any) {
    callback(err instanceof Error ? err : new Error(String(err)));
  }
}
