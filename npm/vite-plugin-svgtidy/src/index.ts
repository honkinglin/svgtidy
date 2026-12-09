import type { Plugin, ResolvedConfig } from 'vite';
import { optimize, type OptimizeOptions } from 'svgtidy';
import fs from 'node:fs';

export interface SvgtidyPluginOptions extends OptimizeOptions {}

const SVG_RE = /\.svg$/i;
const CSS_RE = /\.css$/i;
// url(data:image/svg+xml...) as Vite writes it into CSS for inlined assets: double-quoted,
// single-quoted or unquoted.
const CSS_SVG_DATA_URL_RE =
  /url\((?:"(data:image\/svg\+xml[^"]*)"|'(data:image\/svg\+xml[^']*)'|(data:image\/svg\+xml[^"'()\s]*))\)/g;
const SVG_DATA_URL_RE = /^data:image\/svg\+xml(;charset=[^;,]+)?(;base64)?,(.*)$/s;
const DEFAULT_INLINE_LIMIT = 4096;

function splitId(id: string): { file: string; query: URLSearchParams } {
  const [file, query = ''] = id.split('?', 2);
  return { file, query: new URLSearchParams(query) };
}

// Compact, URL-safe SVG data URL (the same approach Vite uses): swap double quotes for single
// quotes when that is safe, and percent-encode only the characters that need it.
function toDataUrl(svg: string): string {
  let text = svg.trim();
  if (!text.includes("'")) text = text.replace(/"/g, "'");
  const encoded = text.replace(/[\s%#<>"\\{}|^`[\]]/g, (c) =>
    c === ' ' ? '%20' : '%' + c.charCodeAt(0).toString(16).padStart(2, '0'),
  );
  return `data:image/svg+xml,${encoded}`;
}

/**
 * Optimizes imported SVG files with svgtidy while keeping Vite's import semantics:
 *
 * - `import url from './a.svg'` (and `?url`) still gives a URL. In production builds the
 *   SVG is optimized and, like Vite does, inlined as a data URL when it is smaller than
 *   `build.assetsInlineLimit`; larger files are emitted by Vite as usual and optimized in
 *   the bundle. In dev the original file is served unchanged.
 * - `import raw from './a.svg?raw'` gives the optimized SVG markup.
 * - SVGs referenced from CSS (`url(./a.svg)`) are optimized in the build output.
 *
 * Other queries (for example `?react` or `?component` used by other plugins) are left alone.
 */
export default function svgtidyPlugin(options: SvgtidyPluginOptions = {}): Plugin {
  let config: ResolvedConfig;
  const run = (svg: string) => optimize(svg, options);

  // Validate options once up front so mistakes fail early with a clear message.
  run('<svg/>');

  function shouldInline(file: string, content: string): boolean {
    if (config.build.lib) return true;
    const limit = config.build.assetsInlineLimit;
    if (typeof limit === 'function') {
      const decision = limit(file, Buffer.from(content));
      if (decision != null) return decision;
      return Buffer.byteLength(content) < DEFAULT_INLINE_LIMIT;
    }
    return Buffer.byteLength(content) < (limit ?? DEFAULT_INLINE_LIMIT);
  }

  function optimizeCssDataUrls(css: string): string {
    return css.replace(CSS_SVG_DATA_URL_RE, (match, dq, sq, bare) => {
      const parts = SVG_DATA_URL_RE.exec(dq ?? sq ?? bare);
      if (!parts) return match;
      try {
        const [, , base64, data] = parts;
        const svg = base64
          ? Buffer.from(data, 'base64').toString('utf-8')
          : decodeURIComponent(data);
        const replacement = `url("${toDataUrl(run(svg))}")`;
        return replacement.length < match.length ? replacement : match;
      } catch {
        return match;
      }
    });
  }

  return {
    name: 'vite-plugin-svgtidy',
    enforce: 'pre',

    configResolved(resolved) {
      config = resolved;
    },

    load(id) {
      const { file, query } = splitId(id);
      if (!SVG_RE.test(file) || !fs.existsSync(file)) return null;

      const keys = [...query.keys()];
      const isRaw = keys.length === 1 && keys[0] === 'raw';
      const isUrl = keys.length === 0 || (keys.length === 1 && keys[0] === 'url');

      if (isRaw) {
        const optimized = run(fs.readFileSync(file, 'utf-8'));
        return `export default ${JSON.stringify(optimized)}`;
      }

      if (isUrl && config.command === 'build') {
        const optimized = run(fs.readFileSync(file, 'utf-8'));
        if (shouldInline(file, optimized)) {
          return `export default ${JSON.stringify(toDataUrl(optimized))}`;
        }
        // Too large to inline: Vite emits the file (honouring `base`, hashing, dedupe) and
        // generateBundle optimizes it.
      }

      // Dev URL imports and other queries: let Vite (or other plugins) handle them.
      return null;
    },

    generateBundle(_, bundle) {
      for (const output of Object.values(bundle)) {
        if (output.type !== 'asset') continue;

        const isSvg = SVG_RE.test(output.fileName);
        const isCss = CSS_RE.test(output.fileName);
        if (!isSvg && !isCss) continue;

        const source =
          typeof output.source === 'string'
            ? output.source
            : new TextDecoder().decode(output.source);

        // SVG files Vite emitted, and small SVGs it inlined into CSS as data URLs.
        output.source = isSvg ? run(source) : optimizeCssDataUrls(source);
      }
    },
  };
}
