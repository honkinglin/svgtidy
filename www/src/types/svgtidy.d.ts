declare module 'svgtidy' {
  export interface OptimizeOptions {
    precision?: number;
    enable?: string[];
    disable?: string[];
  }
  export function optimize(svg: string, options?: OptimizeOptions): string;
}
