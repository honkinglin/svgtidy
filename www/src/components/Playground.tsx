import { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { optimize, optimizeWithStats, plugins } from 'svgtidy';
import {
  Bug,
  Check,
  Copy,
  FileCode,
  FileDiff,
  FolderOpen,
  Image as ImageIcon,
  Link,
  RotateCcw,
} from 'lucide-react';
import Editor from 'react-simple-code-editor';
import { highlight, languages } from 'prismjs';
import 'prismjs/components/prism-markup';
import 'prismjs/themes/prism-tomorrow.css';
import { diffLines } from '../lib/diff';
import type { DiffLine } from '../lib/diff';
import { Report } from './Report';
import { fromHash, toHash } from '../lib/share';
import type { Preset, Settings } from '../lib/share';

const DEFAULT_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
  <!-- This is a comment that will be removed -->
  <title>Example</title>
  <rect x="10" y="10" width="80" height="80" fill="red"/>
  <circle cx="50" cy="50" r="20" fill="blue" />
</svg>`;

const PLUGINS = plugins();
const PLUGIN_NAMES = new Set(PLUGINS.map(({ name }) => name));

const PRESETS: { name: Preset; precision: number; description: string }[] = [
  { name: 'safe', precision: 3, description: 'Keeps all elements, ids, titles and descriptions' },
  { name: 'default', precision: 3, description: 'What runs without any options' },
  { name: 'aggressive', precision: 2, description: 'Needs a current browser, fewer decimals' },
];

const DEFAULT_SETTINGS: Settings = {
  preset: 'default',
  precision: 3,
  pretty: false,
  enable: [],
  disable: [],
};

/** Coloring longer texts makes typing slow. */
const MAX_HIGHLIGHT = 50_000;

/** The address `/#report` opens the playground ready for a report. */
const REPORT_HASH = '#report';

type View = 'preview' | 'code' | 'diff';

const VIEWS: { name: View; label: string; icon: ReactNode }[] = [
  { name: 'preview', label: 'Preview', icon: <ImageIcon size={16} /> },
  { name: 'code', label: 'Code', icon: <FileCode size={16} /> },
  { name: 'diff', label: 'Diff', icon: <FileDiff size={16} /> },
];

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message.replace(/^svgtidy: /, '') : String(error);
}

function toDataUrl(svg: string) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function CodeEditor(props: {
  value: string;
  onChange?: (value: string) => void;
  label: string;
  id: string;
}) {
  const { value, onChange, label, id } = props;
  return (
    <div className="flex-1 w-full relative bg-[#282c34] overflow-auto max-h-[600px]">
      <Editor
        value={value}
        onValueChange={onChange ?? (() => {})}
        highlight={(code) =>
          code.length > MAX_HIGHLIGHT
            ? code.replace(/&/g, '&amp;').replace(/</g, '&lt;')
            : highlight(code, languages.markup, 'markup')
        }
        padding={20}
        className="font-mono text-sm leading-relaxed min-h-full"
        style={{
          fontFamily: '"Fira Code", "Fira Mono", monospace',
          fontSize: 14,
          backgroundColor: '#282c34',
          color: '#abb2bf',
          minHeight: '100%',
        }}
        textareaId={id}
        aria-label={label}
        readOnly={!onChange}
      />
    </div>
  );
}

function Picture({ svg, label }: { svg: string; label: string }) {
  return (
    <figure className="flex-1 min-w-0 flex flex-col">
      <figcaption className="text-xs text-text-muted text-center py-2">{label}</figcaption>
      <div className="flex-1 flex items-center justify-center p-4 min-h-[260px] bg-[radial-gradient(#e5e7eb_1px,transparent_1px)] dark:bg-[radial-gradient(#334155_1px,transparent_1px)] [background-size:20px_20px]">
        {/* An <img> runs no scripts, whatever is in the SVG. */}
        <img src={toDataUrl(svg)} alt={label} className="w-full h-[240px] object-contain" />
      </div>
    </figure>
  );
}

const DIFF_STYLES: Record<DiffLine['type'], { sign: string; className: string }> = {
  same: { sign: ' ', className: 'text-[#abb2bf]' },
  removed: { sign: '-', className: 'bg-red-500/20 text-red-200' },
  added: { sign: '+', className: 'bg-green-500/20 text-green-200' },
};

function Diff({ input, settings }: { input: string; settings: Settings }) {
  const lines = useMemo(() => {
    // Both indented the same way, so that only real changes show up.
    const before = optimize(input, { plugins: [], pretty: true });
    return diffLines(before, optimize(input, { ...settings, pretty: true }));
  }, [input, settings]);

  return (
    <div className="flex-1 bg-[#282c34] overflow-auto max-h-[600px] py-4 font-mono text-[13px] leading-relaxed">
      {lines.map(({ type, text }, i) => (
        <div
          key={i}
          className={`px-4 whitespace-pre-wrap break-all ${DIFF_STYLES[type].className}`}
        >
          {DIFF_STYLES[type].sign} {text}
        </div>
      ))}
    </div>
  );
}

export function Playground() {
  const [input, setInput] = useState(DEFAULT_SVG);
  const [settings, setSettings] = useState(DEFAULT_SETTINGS);
  const deferredInput = useDeferredValue(input);
  const deferredSettings = useDeferredValue(settings);
  const [view, setView] = useState<View>('preview');
  const [done, setDone] = useState<'copy' | 'link' | null>(null);
  const [linkError, setLinkError] = useState(false);
  const [isReporting, setIsReporting] = useState(false);
  const section = useRef<HTMLElement>(null);

  useEffect(() => {
    const load = async () => {
      if (window.location.hash === REPORT_HASH) {
        setIsReporting(true);
        section.current?.scrollIntoView();
        return;
      }
      const shared = await fromHash(window.location.hash);
      if (!shared) return;
      const known = (names: string[]) => names.filter((name) => PLUGIN_NAMES.has(name));
      const { enable, disable } = shared.settings;
      setInput(shared.svg);
      setSettings({ ...shared.settings, enable: known(enable), disable: known(disable) });
      section.current?.scrollIntoView();
    };
    void load();
    window.addEventListener('hashchange', load);
    return () => window.removeEventListener('hashchange', load);
  }, []);

  const { result, error } = useMemo(() => {
    if (!deferredInput.trim()) return { result: null, error: null };
    try {
      const options = { ...deferredSettings, strict: true };
      return { result: optimizeWithStats(deferredInput, options), error: null };
    } catch (error) {
      return { result: null, error: errorMessage(error) };
    }
  }, [deferredInput, deferredSettings]);

  const applied = useMemo(() => new Set(result?.plugins), [result]);
  const appliedNames = useMemo(() => [...applied], [applied]);
  const inputSize = useMemo(() => new Blob([deferredInput]).size, [deferredInput]);
  const change =
    result && inputSize > 0 ? ((result.outputSize / inputSize - 1) * 100).toFixed(1) : null;

  const isInPreset = (name: string) =>
    PLUGINS.find((plugin) => plugin.name === name)!.presets.includes(settings.preset);
  const isOn = (name: string) =>
    settings.enable.includes(name) || (isInPreset(name) && !settings.disable.includes(name));
  const toggle = (name: string) => {
    const on = !isOn(name);
    const without = (names: string[]) => names.filter((other) => other !== name);
    const enable = without(settings.enable);
    const disable = without(settings.disable);
    if (on !== isInPreset(name)) (on ? enable : disable).push(name);
    setSettings({ ...settings, enable, disable });
  };

  const copy = async (what: 'copy' | 'link') => {
    try {
      let text = result?.data ?? '';
      if (what === 'link') {
        const hash = await toHash({ svg: input, settings });
        // Without an entry in the history for every link.
        window.history.replaceState(window.history.state, '', hash);
        text = window.location.href;
      }
      setLinkError(false);
      await navigator.clipboard.writeText(text);
      setDone(what);
      setTimeout(() => setDone(null), 2000);
    } catch {
      setLinkError(true);
    }
  };

  const closeReport = () => {
    setIsReporting(false);
    // So that the link in the header works again.
    if (window.location.hash === REPORT_HASH) {
      window.history.replaceState(window.history.state, '', window.location.pathname);
    }
  };

  const button =
    'p-1.5 rounded flex items-center justify-center text-text-muted hover:text-text hover:bg-black/5 dark:hover:bg-white/5 transition-colors disabled:opacity-40';

  return (
    <section
      id="playground"
      ref={section}
      className="py-20 bg-surface border-t border-border scroll-mt-16"
    >
      <div className="container mx-auto px-5">
        <div className="text-center mb-10">
          <h2 className="text-3xl font-bold mb-3">Interactive Playground</h2>
          <p className="text-text-muted">
            Paste your SVG below. It is optimized in your browser and not uploaded.
          </p>
        </div>

        <div className="bg-bg border border-border rounded-xl px-4 py-3 mb-6 text-sm">
          <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
            <div className="flex bg-border rounded p-0.5 gap-0.5" role="group" aria-label="Preset">
              {PRESETS.map(({ name, precision, description }) => (
                <button
                  key={name}
                  title={description}
                  aria-pressed={settings.preset === name}
                  className={`px-3 py-1 rounded transition-colors ${settings.preset === name ? 'bg-surface text-primary shadow-sm' : 'text-text-muted hover:text-text'}`}
                  onClick={() =>
                    setSettings({ ...settings, preset: name, precision, enable: [], disable: [] })
                  }
                >
                  {name}
                </button>
              ))}
            </div>
            <label className="flex items-center gap-2">
              Precision
              <input
                type="range"
                min={0}
                max={8}
                value={settings.precision}
                onChange={(event) =>
                  setSettings({ ...settings, precision: Number(event.target.value) })
                }
                className="accent-primary"
              />
              <span className="font-mono w-3">{settings.precision}</span>
            </label>
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={settings.pretty}
                onChange={(event) => setSettings({ ...settings, pretty: event.target.checked })}
                className="accent-primary"
              />
              Pretty
            </label>
            <div className="flex items-center gap-1 ml-auto">
              <button
                className={button}
                title="Reset the options"
                aria-label="Reset the options"
                onClick={() => setSettings(DEFAULT_SETTINGS)}
              >
                <RotateCcw size={16} />
              </button>
              <button className={`${button} gap-2 px-2`} onClick={() => copy('link')}>
                {done === 'link' ? <Check size={16} /> : <Link size={16} />}
                {done === 'link' ? 'Link copied' : 'Share'}
              </button>
              <button
                className={`${button} gap-2 px-2`}
                aria-expanded={isReporting}
                onClick={() => (isReporting ? closeReport() : setIsReporting(true))}
              >
                <Bug size={16} />
                Report a problem
              </button>
            </div>
          </div>
          {linkError && (
            <p className="text-red-500 mt-2" role="alert">
              Could not write to the clipboard.
              {window.location.hash && ' The link is in the address bar.'}
            </p>
          )}
          <details className="mt-3">
            <summary className="cursor-pointer text-text-muted hover:text-text">
              Plugins ({PLUGINS.filter(({ name }) => isOn(name)).length} on, {applied.size} changed
              something)
            </summary>
            <div className="grid sm:grid-cols-2 lg:grid-cols-4 gap-x-4 gap-y-1 mt-3">
              {PLUGINS.map(({ name }) => (
                <label key={name} className="flex items-center gap-2 min-w-0">
                  <input
                    type="checkbox"
                    checked={isOn(name)}
                    onChange={() => toggle(name)}
                    className="accent-primary"
                  />
                  <span
                    className={`truncate font-mono text-xs ${applied.has(name) ? 'text-primary font-semibold' : ''}`}
                    title={applied.has(name) ? `${name} changed something` : name}
                  >
                    {name}
                  </span>
                </label>
              ))}
            </div>
          </details>
        </div>

        {isReporting && (
          <Report
            svg={deferredInput === DEFAULT_SVG ? '' : deferredInput}
            settings={deferredSettings}
            output={result?.data ?? null}
            error={error}
            applied={appliedNames}
            onClose={closeReport}
          />
        )}

        <div className="grid md:grid-cols-2 gap-6 md:min-h-[450px]">
          <div className="min-w-0 flex flex-col bg-bg border border-border rounded-xl overflow-hidden shadow-sm">
            <div className="flex justify-between items-center px-4 py-3 bg-surface border-b border-border h-[50px]">
              <span className="font-semibold text-sm">Input SVG</span>
              <div className="flex items-center gap-3">
                <span className="text-xs px-2 py-1 bg-border rounded text-text-muted font-mono">
                  {inputSize} bytes
                </span>
                <label
                  className={`${button} cursor-pointer focus-within:ring-2 focus-within:ring-primary`}
                  title="Open a file"
                >
                  <FolderOpen size={16} />
                  <input
                    type="file"
                    accept=".svg,image/svg+xml"
                    aria-label="Open a file"
                    className="sr-only"
                    onChange={async (event) => {
                      const field = event.target;
                      const file = field.files?.[0];
                      if (file) setInput(await file.text());
                      // So that the same file can be opened again.
                      field.value = '';
                    }}
                  />
                </label>
              </div>
            </div>
            <CodeEditor value={input} onChange={setInput} label="Input SVG" id="input-editor" />
          </div>

          <div className="min-w-0 flex flex-col bg-bg border border-border rounded-xl overflow-hidden shadow-sm">
            <div className="flex justify-between items-center gap-2 px-4 py-3 bg-surface border-b border-border h-[50px]">
              <span className="font-semibold text-sm hidden sm:inline">Optimized SVG</span>
              <div className="flex items-center gap-3">
                {result && (
                  <span className="text-xs px-2 py-1 rounded font-mono whitespace-nowrap bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-400">
                    {result.outputSize} bytes ({Number(change) > 0 ? '+' : ''}
                    {change}%)
                  </span>
                )}
                <div className="flex bg-border rounded p-0.5 gap-0.5" role="group" aria-label="View">
                  {VIEWS.map(({ name, label, icon }) => (
                    <button
                      key={name}
                      className={`p-1.5 rounded flex items-center justify-center transition-colors ${view === name ? 'bg-surface text-primary shadow-sm' : 'text-text-muted hover:text-text hover:bg-black/5 dark:hover:bg-white/5'}`}
                      onClick={() => setView(name)}
                      title={label}
                      aria-label={label}
                      aria-pressed={view === name}
                    >
                      {icon}
                    </button>
                  ))}
                </div>
                <button
                  className={button}
                  onClick={() => copy('copy')}
                  disabled={!result}
                  title="Copy to clipboard"
                  aria-label="Copy to clipboard"
                >
                  {done === 'copy' ? <Check size={16} /> : <Copy size={16} />}
                </button>
              </div>
            </div>

            {error && (
              <div className="p-5 text-red-500 text-sm" role="alert">
                {error}
              </div>
            )}
            {result && view === 'preview' && (
              <div className="flex-1 flex divide-x divide-border">
                <Picture svg={deferredInput} label="Original" />
                <Picture svg={result.data} label="Optimized" />
              </div>
            )}
            {result && view === 'code' && (
              <CodeEditor value={result.data} label="Optimized SVG" id="output-editor" />
            )}
            {result && view === 'diff' && (
              <Diff input={deferredInput} settings={deferredSettings} />
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
