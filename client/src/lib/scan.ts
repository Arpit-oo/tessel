/**
 * QR scan flow for the app. The barcode plugin renders the camera *behind* the WebView, so while
 * scanning the page gets `html.scanning` (see theme.css) to turn transparent. Android Back cancels.
 * The plugin is injected so the flow is testable.
 */
import { parsePairUrl } from './host';

export interface ScanPlugin<F = unknown> {
  scan(opts: { windowed: boolean; formats: F[] }): Promise<{ content: string }>;
  cancel(): Promise<void>;
  /** `Format.QRCode`. */
  qrFormat: F;
}

export type ScanResult =
  | { host: string; code: string }
  | { cancelled: true }
  /** Scanned something that is not Tessel's pair QR. */
  | { invalid: true };

export interface ScanEnv {
  /** Gets the `scanning` class while the camera is up. */
  root: { classList: { add(c: string): void; remove(c: string): void } };
  /** Call `cb` on Android Back; returns a disposer that also drops the history entry it made. */
  onBack(cb: () => void): () => void;
}

/** Back button = `popstate` on a history entry pushed for the duration of the scan. */
function browserEnv(): ScanEnv {
  return {
    root: document.documentElement,
    onBack(cb) {
      history.pushState({ scanning: true }, '');
      let popped = false;
      const on = () => { popped = true; cb(); };
      window.addEventListener('popstate', on, { once: true });
      return () => {
        window.removeEventListener('popstate', on);
        if (!popped) history.back();
      };
    },
  };
}

export interface ScanHandle {
  result: Promise<ScanResult>;
  cancel(): void;
}

export function scanFlow<F>(plugin: ScanPlugin<F>, env: ScanEnv = browserEnv()): ScanHandle {
  let cancelled = false;
  let stopBack = () => {};
  const cancel = () => {
    if (cancelled) return;
    cancelled = true;
    void plugin.cancel().catch(() => {});
  };
  env.root.classList.add('scanning');
  stopBack = env.onBack(cancel);

  const result = (async (): Promise<ScanResult> => {
    try {
      const r = await plugin.scan({ windowed: true, formats: [plugin.qrFormat] });
      if (cancelled) return { cancelled: true };
      return parsePairUrl(r.content) ?? { invalid: true };
    } catch (e) {
      if (cancelled || /cancel/i.test(String(e))) return { cancelled: true };
      throw e;
    } finally {
      env.root.classList.remove('scanning');
      stopBack();
    }
  })();
  return { result, cancel };
}
