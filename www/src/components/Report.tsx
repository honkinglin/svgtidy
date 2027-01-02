import { useEffect, useRef, useState } from 'react';
import { Check, Copy, ExternalLink, X } from 'lucide-react';
import { compare, findCauses } from '../lib/compare';
import type { Comparison } from '../lib/compare';
import { issueUrl } from '../lib/report';
import { toHash } from '../lib/share';
import type { Settings } from '../lib/share';

interface Props {
  /** Empty if the user has not put one into the playground yet. */
  svg: string;
  settings: Settings;
  /** Null if there was an error. */
  output: string | null;
  error: string | null;
  /** The plugins that changed something. */
  applied: string[];
  onClose: () => void;
}

interface Result {
  comparison: Comparison | null;
  /** In the words of the issue. */
  finding: string;
  url: string;
  hasSvg: boolean;
}

async function examine({ svg, settings, output, error, applied }: Omit<Props, 'onClose'>): Promise<Result> {
  let comparison: Comparison | null = null;
  let finding = '';
  if (output !== null) {
    try {
      comparison = await compare(svg, output);
      const percent = (comparison.different * 100).toFixed(2);
      if (comparison.isSame) {
        finding = 'The playground finds no difference in this browser.';
      } else {
        const { plugins, precision } = await findCauses(svg, settings, applied);
        finding = `${percent}% of the pixels are different in this browser.`;
        if (plugins.length > 0) {
          const names = plugins.map((name) => `\`${name}\``);
          finding += ` It looks right without ${names.join(', or without ')}.`;
        } else if (precision !== null) {
          finding += ` It looks right with a precision of ${precision}.`;
        } else {
          finding += ' Turning off a single plugin or a higher precision does not help.';
        }
      }
    } catch {
      finding = 'The playground could not compare the images in this browser.';
    }
  }
  const link = `${window.location.origin}/${await toHash({ svg, settings })}`;
  return { comparison, finding, ...issueUrl({ svg, settings, link, error, finding }) };
}

/** Checks an SVG, and prepares an issue with everything that is needed to reproduce the problem. */
export function Report(props: Props) {
  const { svg, settings, output, error, applied, onClose } = props;
  const [result, setResult] = useState<Result | null>(null);
  const [copied, setCopied] = useState<'copied' | 'saved' | null>(null);
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!svg.trim()) return;
    let isCurrent = true;
    // Not for every key while typing.
    const timer = setTimeout(async () => {
      const result = await examine({ svg, settings, output, error, applied });
      if (isCurrent) {
        setResult(result);
        setCopied(null);
      }
    }, 300);
    return () => {
      isCurrent = false;
      clearTimeout(timer);
      setResult(null);
    };
  }, [svg, settings, output, error, applied]);

  useEffect(() => {
    panel.current?.focus();
    panel.current?.scrollIntoView({ block: 'nearest' });
  }, []);

  const copyImage = async (canvas: HTMLCanvasElement) => {
    const toBlob = () =>
      new Promise<Blob>((resolve, reject) =>
        canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('No image'))), 'image/png'),
      );
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': toBlob() })]);
      setCopied('copied');
    } catch {
      const link = document.createElement('a');
      link.href = canvas.toDataURL('image/png');
      link.download = 'svgtidy-comparison.png';
      link.click();
      setCopied('saved');
    }
  };

  const comparison = result?.comparison;
  return (
    <div
      ref={panel}
      tabIndex={-1}
      role="region"
      aria-label="Report a problem"
      className="bg-bg border border-primary rounded-xl px-4 py-4 mb-6 text-sm outline-none scroll-mt-20"
    >
      <div className="flex justify-between items-start gap-4">
        <div>
          <h3 className="font-semibold text-base">Report a problem</h3>
          <p className="text-text-muted mt-1">
            Put the SVG below and choose your options. This prepares an issue on GitHub with the SVG,
            the options, the version and your browser. You can change everything before you submit it.
          </p>
        </div>
        <button
          className="p-1.5 rounded text-text-muted hover:text-text"
          onClick={onClose}
          aria-label="Close"
          title="Close"
        >
          <X size={16} />
        </button>
      </div>

      <div className="mt-3" aria-live="polite">
        {!svg.trim() ? (
          <p className="font-medium">Paste your SVG below first, or open a file.</p>
        ) : !result ? (
          <p className="text-text-muted">Comparing the images…</p>
        ) : (
          <>
            <p className={comparison?.isSame ? '' : 'font-medium'}>
              {error ? 'The SVG can not be optimized. The error will be in the issue.' : result.finding.replace(/`/g, '')}
              {comparison?.isSame && ' If you see one, describe it in the issue.'}
            </p>
            {comparison && (
              <Picture canvas={comparison.image} />
            )}
            {!result.hasSvg && (
              <p className="mt-3 font-medium">
                The SVG is too large for a link. Please attach it to the issue, as a .zip file.
              </p>
            )}
            <div className="flex flex-wrap items-center gap-3 mt-4">
              {comparison && (
                <button
                  className="flex items-center gap-2 px-3 py-2 rounded border border-border hover:bg-surface"
                  onClick={() => copyImage(comparison.image)}
                >
                  {copied ? <Check size={16} /> : <Copy size={16} />}
                  {copied === 'copied'
                    ? 'Copied, paste it into the issue'
                    : copied === 'saved'
                      ? 'Saved, drag it into the issue'
                      : 'Copy the images'}
                </button>
              )}
              <a
                className="flex items-center gap-2 px-3 py-2 rounded bg-primary text-white no-underline"
                href={result.url}
                target="_blank"
                rel="noreferrer"
              >
                <ExternalLink size={16} />
                Continue on GitHub
              </a>
              <span className="text-text-muted">
                Issues are public. This sends the SVG to GitHub.
              </span>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Picture({ canvas }: { canvas: HTMLCanvasElement }) {
  return (
    <img
      src={canvas.toDataURL('image/png')}
      alt="Original, optimized and the differences"
      className="mt-3 max-h-[260px] max-w-full rounded border border-border"
    />
  );
}
