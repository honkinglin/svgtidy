import { optimize } from 'svgtidy';
import type { Settings } from './share';

/** The longer side of the rendered images, in pixels. */
const SIZE = 512;
/** A pixel is different if a channel changes by more than this, of 255. As in the render tests. */
const TOLERANCE = 32;
/** The share of pixels that may differ from rounding. */
const MAX_DIFFERENT = 0.0002;

export interface Comparison {
  /** The share of pixels that look different, 0 to 1. */
  different: number;
  isSame: boolean;
  /** Original, optimized and the differences side by side. */
  image: HTMLCanvasElement;
}

function parse(svg: string) {
  const root = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement;
  if (root.localName !== 'svg' || root.querySelector('parsererror')) {
    throw new Error('The browser can not show this SVG.');
  }
  return root;
}

async function render(svg: string, width: number, height: number): Promise<ImageData> {
  const root = parse(svg);
  // Firefox does not draw images without a size.
  root.setAttribute('width', String(width));
  root.setAttribute('height', String(height));
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(root))}`;
  await image.decode();
  const context = createContext(width, height);
  context.drawImage(image, 0, 0, width, height);
  return context.getImageData(0, 0, width, height);
}

function createContext(width: number, height: number) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return canvas.getContext('2d', { willReadFrequently: true })!;
}

/** The size to render at, from the original. */
function sizeOf(svg: string): [number, number] {
  const root = parse(svg);
  const viewBox = (root.getAttribute('viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
  const [width, height] = [viewBox[2], viewBox[3]];
  if (width > 0 && height > 0) {
    const scale = SIZE / Math.max(width, height);
    return [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
  }
  // Without a viewBox the content does not scale.
  const length = (name: string) => {
    const value = root.getAttribute(name) ?? '';
    return /^\s*[\d.]+(px)?\s*$/.test(value) ? Math.ceil(parseFloat(value)) : 0;
  };
  const clamp = (value: number, missing: number) => Math.min(value || missing, 2048);
  return [clamp(length('width'), 300), clamp(length('height'), 150)];
}

function findDifferences(a: ImageData, b: ImageData) {
  const marks = new ImageData(a.width, a.height);
  let count = 0;
  for (let i = 0; i < a.data.length; i += 4) {
    const alpha = [a.data[i + 3], b.data[i + 3]];
    let isDifferent = Math.abs(alpha[0] - alpha[1]) > TOLERANCE;
    for (let channel = 0; channel < 3; channel++) {
      // Colors do not matter where nothing can be seen.
      const before = (a.data[i + channel] * alpha[0]) / 255;
      const after = (b.data[i + channel] * alpha[1]) / 255;
      isDifferent ||= Math.abs(before - after) > TOLERANCE;
    }
    if (isDifferent) {
      count++;
      marks.data.set([220, 38, 38, 255], i);
    }
  }
  return { marks, different: count / (a.width * a.height) };
}

function drawSideBySide(images: [string, ImageData][]): HTMLCanvasElement {
  const { width, height } = images[0][1];
  const [gap, top] = [16, 32];
  const column = Math.max(width, 120);
  const context = createContext(images.length * (column + gap) + gap, height + top + gap);
  context.fillStyle = '#fff';
  context.fillRect(0, 0, context.canvas.width, context.canvas.height);
  images.forEach(([label, data], i) => {
    const x = gap + i * (column + gap);
    context.fillStyle = '#374151';
    context.font = '14px sans-serif';
    context.fillText(label, x, 21);
    // putImageData would replace the background.
    const picture = createContext(width, height);
    picture.putImageData(data, 0, 0);
    context.fillStyle = '#e5e7eb';
    context.fillRect(x - 1, top - 1, width + 2, height + 2);
    context.fillStyle = '#fff';
    context.fillRect(x, top, width, height);
    context.drawImage(picture.canvas, x, top);
  });
  return context.canvas;
}

/** Renders both in this browser. */
export async function compare(original: string, optimized: string): Promise<Comparison> {
  const [width, height] = sizeOf(original);
  const before = await render(original, width, height);
  const after = await render(optimized, width, height);
  const { marks, different } = findDifferences(before, after);
  const percent = `${(different * 100).toFixed(2)}%`;
  return {
    different,
    isSame: different <= MAX_DIFFERENT,
    image: drawSideBySide([
      ['Original', before],
      ['Optimized', after],
      [`Different: ${percent}`, marks],
    ]),
  };
}

/**
 * What causes the difference: plugins without which the SVG looks the same, or else the precision
 * that it takes.
 */
export async function findCauses(svg: string, settings: Settings, applied: string[]) {
  const [width, height] = sizeOf(svg);
  const before = await render(svg, width, height);
  const looksSame = async (settings: Settings) => {
    const after = await render(optimize(svg, settings), width, height).catch(() => null);
    return after !== null && findDifferences(before, after).different <= MAX_DIFFERENT;
  };

  const plugins: string[] = [];
  for (const name of applied) {
    const enable = settings.enable.filter((other) => other !== name);
    const disable = [...settings.disable, name];
    if (await looksSame({ ...settings, enable, disable })) plugins.push(name);
  }
  if (plugins.length > 0) return { plugins, precision: null };

  for (let precision = settings.precision + 1; precision <= 8; precision++) {
    if (await looksSame({ ...settings, precision })) return { plugins, precision };
  }
  return { plugins, precision: null };
}
