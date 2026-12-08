import { afterEach, describe, expect, it, vi } from 'vitest';
import { keepAwake } from './wake';

describe('keepAwake', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('does nothing in the app (native keeps the screen on)', () => {
    const createElement = vi.fn();
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('isSecureContext', false);
    vi.stubGlobal('document', { createElement });
    const release = keepAwake();
    expect(createElement).not.toHaveBeenCalled();
    expect(() => release()).not.toThrow();
  });
});
