/// <reference types="svelte" />
/// <reference types="vite/client" />

/** `version` from package.json, injected by Vite. */
declare const __APP_VERSION__: string;

declare module 'lucide/dist/esm/icons/*.mjs' {
  const node: [string, Record<string, string | number>][];
  export default node;
}
