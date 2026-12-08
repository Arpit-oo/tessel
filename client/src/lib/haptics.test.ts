import { afterEach, describe, expect, it, vi } from 'vitest';

const vibrate = vi.fn(async (_ms: number) => null);
const selectionFeedback = vi.fn(async () => null);
vi.mock('@tauri-apps/plugin-haptics', () => ({ vibrate, selectionFeedback }));

import { buzz, pulses } from './haptics';

describe('pulses', () => {
  it('turns on/off patterns into timed pulses', () => {
    expect(pulses(10)).toEqual([{ at: 0, ms: 10 }]);
    expect(pulses([30, 60, 30])).toEqual([{ at: 0, ms: 30 }, { at: 90, ms: 30 }]);
    expect(pulses([180, 90, 180, 90, 420])).toEqual([
      { at: 0, ms: 180 }, { at: 270, ms: 180 }, { at: 540, ms: 420 },
    ]);
    expect(pulses([0, 50, 20])).toEqual([{ at: 50, ms: 20 }]);
  });
});

describe('buzz', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
    vibrate.mockClear();
    selectionFeedback.mockClear();
  });
  const storage = (v: string | null) => ({ getItem: () => v });

  it('uses navigator.vibrate in the browser', () => {
    const nv = vi.fn();
    vi.stubGlobal('window', {});
    vi.stubGlobal('localStorage', storage(null));
    vi.stubGlobal('navigator', { vibrate: nv });
    buzz('attention');
    expect(nv).toHaveBeenCalledWith([30, 60, 30]);
    expect(vibrate).not.toHaveBeenCalled();
  });

  it('plays the pattern through the native plugin in the app', async () => {
    vi.useFakeTimers();
    const nv = vi.fn();
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', storage(null));
    vi.stubGlobal('navigator', { vibrate: nv });
    buzz('attention');
    await vi.waitFor(() => expect(vibrate).toHaveBeenCalledTimes(1));
    expect(vibrate).toHaveBeenLastCalledWith(30);
    vi.advanceTimersByTime(90);
    expect(vibrate).toHaveBeenCalledTimes(2);
    expect(nv).not.toHaveBeenCalled();
  });

  it('ticks on snap: 5 ms in the browser, a selection click in the app', async () => {
    const nv = vi.fn();
    vi.stubGlobal('localStorage', storage(null));
    vi.stubGlobal('navigator', { vibrate: nv });
    vi.stubGlobal('window', {});
    buzz('tick');
    expect(nv).toHaveBeenCalledWith(5);
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    buzz('tick');
    await vi.waitFor(() => expect(selectionFeedback).toHaveBeenCalledTimes(1));
    expect(vibrate).not.toHaveBeenCalled();
    expect(nv).toHaveBeenCalledTimes(1);
  });

  it('respects the opt-out in both modes', async () => {
    const nv = vi.fn();
    vi.stubGlobal('navigator', { vibrate: nv });
    vi.stubGlobal('localStorage', storage('off'));
    vi.stubGlobal('window', {});
    buzz('press');
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    buzz('press');
    await new Promise((r) => setTimeout(r, 0));
    expect(nv).not.toHaveBeenCalled();
    expect(vibrate).not.toHaveBeenCalled();
  });
});
