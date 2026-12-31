export type Preset = 'safe' | 'default' | 'aggressive';

export interface Settings {
  preset: Preset;
  precision: number;
  pretty: boolean;
  /** Plugins that differ from the preset. */
  enable: string[];
  disable: string[];
}

export interface Shared {
  svg: string;
  settings: Settings;
}

const PREFIX = '#playground=';

async function pipe(bytes: Uint8Array<ArrayBuffer>, stream: GenericTransformStream) {
  const result = new Blob([bytes]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(result).arrayBuffer());
}

/** Everything is after the `#`, which browsers do not send to the server. */
export async function toHash(shared: Shared): Promise<string> {
  const json = new TextEncoder().encode(JSON.stringify(shared));
  const bytes = await pipe(json, new CompressionStream('deflate-raw'));
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return PREFIX + btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Null if there is nothing in the hash, or nothing that makes sense. */
export async function fromHash(hash: string): Promise<Shared | null> {
  if (!hash.startsWith(PREFIX)) return null;
  try {
    const binary = atob(hash.slice(PREFIX.length).replace(/-/g, '+').replace(/_/g, '/'));
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    const json = await pipe(bytes, new DecompressionStream('deflate-raw'));
    return check(JSON.parse(new TextDecoder().decode(json)));
  } catch {
    return null;
  }
}

/** Anyone can write a link, so nothing in it can be relied on. */
function check(value: unknown): Shared | null {
  const { svg, settings } = (value ?? {}) as { svg?: unknown; settings?: Partial<Settings> };
  if (typeof svg !== 'string' || typeof settings !== 'object' || settings === null) return null;
  const { preset, precision, pretty } = settings;
  const names = (list: unknown) =>
    Array.isArray(list) ? list.filter((name): name is string => typeof name === 'string') : [];
  return {
    svg,
    settings: {
      preset: preset === 'safe' || preset === 'aggressive' ? preset : 'default',
      precision:
        Number.isInteger(precision) && precision! >= 0 && precision! <= 8 ? precision! : 3,
      pretty: pretty === true,
      enable: names(settings.enable),
      disable: names(settings.disable),
    },
  };
}
