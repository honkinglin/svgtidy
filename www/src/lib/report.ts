import type { Settings } from './share';

declare const __SVGTIDY_VERSION__: string;

const NEW_ISSUE = 'https://github.com/honkinglin/svgtidy/issues/new';
/** GitHub answers longer addresses with an error. */
const MAX_URL = 7500;

export interface Evidence {
  svg: string;
  settings: Settings;
  /** A link to the playground with the SVG and the options. */
  link: string;
  /** If the SVG can't be optimized at all. */
  error: string | null;
  /** What the comparison of the images found, in one or more sentences. */
  finding: string;
}

/** Such as `Firefox 140 on macOS`. */
export function browserName(userAgent: string): string {
  const browsers: [string, RegExp][] = [
    ['Edge', /Edg\w*\/(\d+)/],
    ['Opera', /OPR\/(\d+)/],
    ['Firefox', /(?:Firefox|FxiOS)\/(\d+)/],
    ['Chrome', /(?:Chrome|CriOS)\/(\d+)/],
    ['Safari', /Version\/([\d.]+).*Safari/],
  ];
  const systems: [string, RegExp][] = [
    ['Android', /Android/],
    ['iOS', /iPhone|iPad/],
    ['Windows', /Windows/],
    ['macOS', /Mac OS X/],
    ['Linux', /Linux/],
  ];
  const browser = browsers.find(([, pattern]) => pattern.test(userAgent));
  const system = systems.find(([, pattern]) => pattern.test(userAgent));
  const version = browser && userAgent.match(browser[1])![1];
  return `${browser ? `${browser[0]} ${version}` : 'Unknown browser'}${system ? ` on ${system[0]}` : ''}`;
}

function codeBlock(text: string, language: string) {
  // The fence has to be longer than any in the text.
  const longest = Math.max(2, ...(text.match(/`+/g) ?? []).map((ticks) => ticks.length));
  const fence = '`'.repeat(longest + 1);
  return `${fence}${language}\n${text}\n${fence}`;
}

export function options({ preset, precision, pretty, enable, disable }: Settings): string {
  const used = {
    preset,
    precision,
    ...(pretty && { pretty }),
    ...(enable.length > 0 && { enable }),
    ...(disable.length > 0 && { disable }),
  };
  return JSON.stringify(used);
}

/** A new issue on GitHub with the form filled in. Nothing is sent before the user submits it. */
export function issueUrl(evidence: Evidence): { url: string; hasSvg: boolean } {
  const { svg, settings, link, error, finding } = evidence;
  const code = codeBlock(svg, 'svg');
  const shared = `[Open in the playground](${link})`;
  const fill = (source: string) => {
    const version = __SVGTIDY_VERSION__;
    const browser = browserName(navigator.userAgent);
    const fields: Record<string, string> = error
      ? {
          template: 'bug.yml',
          problem: `The playground shows this error:\n\n${codeBlock(error, '')}`,
          steps: `${source}\n\nOptions: \`${options(settings)}\``,
          usage: 'Playground',
          version: `svgtidy ${version}, ${browser}`,
        }
      : {
          template: 'rendering.yml',
          svg: source,
          difference: finding,
          version,
          options: options(settings),
          renderer: browser,
        };
    return `${NEW_ISSUE}?${new URLSearchParams(fields)}`;
  };

  for (const source of [`${shared}\n\n${code}`, shared, code]) {
    const url = fill(source);
    if (url.length <= MAX_URL) return { url, hasSvg: true };
  }
  const missing = '(The SVG is too large for a link. Please attach it here, as a .zip file.)';
  return { url: fill(missing), hasSvg: false };
}
