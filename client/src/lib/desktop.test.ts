import { describe, expect, it } from 'vitest';
import { describeViewport, fitScale, isTyping, naturalOrientation, previewSize, shortcutOf } from './desktop';

describe('preview_size_defaults_and_orientation', () => {
  it('defaults to a 1920 × 1200 landscape tablet', () => {
    expect(previewSize(undefined, 'landscape')).toEqual({ w: 1920, h: 1200 });
    expect(previewSize(null, 'portrait')).toEqual({ w: 1200, h: 1920 });
    expect(previewSize({ w: 0, h: 0 }, 'landscape')).toEqual({ w: 1920, h: 1200 });
  });
  it("turns the device's last screen to the orientation being edited", () => {
    // Reported while held upright: still previews landscape as the long side across.
    expect(previewSize({ w: 800, h: 1340 }, 'landscape')).toEqual({ w: 1340, h: 800 });
    expect(previewSize({ w: 800, h: 1340 }, 'portrait')).toEqual({ w: 800, h: 1340 });
    expect(previewSize({ w: 1340, h: 800 }, 'portrait')).toEqual({ w: 800, h: 1340 });
  });
  it('starts on the orientation the device was last in', () => {
    expect(naturalOrientation(undefined)).toBe('landscape');
    expect(naturalOrientation({ w: 800, h: 1340 })).toBe('portrait');
    expect(naturalOrientation({ w: 1340, h: 800 })).toBe('landscape');
  });
  it('fits the frame into the canvas, capped', () => {
    expect(fitScale({ w: 1920, h: 1200 }, { w: 1000, h: 700 }, 20)).toBeCloseTo(0.5);
    expect(fitScale({ w: 800, h: 1340 }, { w: 1440, h: 710 }, 20)).toBeCloseTo(0.5);
    expect(fitScale({ w: 400, h: 300 }, { w: 4000, h: 3000 }, 0)).toBe(1.5);
    expect(fitScale({ w: 1920, h: 1200 }, { w: 0, h: 0 })).toBe(0.05);
  });
  it('describes a viewport', () => {
    expect(describeViewport({ w: 1340, h: 800, dpr: 1.5 })).toBe('1340 × 800 · 1.5×');
    expect(describeViewport({ w: 1920, h: 1200, dpr: 1 })).toBe('1920 × 1200');
    expect(describeViewport(null)).toBe('Screen size not reported yet');
  });
});

describe('keyboard_shortcuts_map_to_ops', () => {
  const k = (key: string, mods: Partial<Record<'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey', boolean>> = {}) => ({
    key, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods,
  });
  it('undo / redo', () => {
    expect(shortcutOf(k('z', { ctrlKey: true }))).toBe('undo');
    expect(shortcutOf(k('z', { metaKey: true }))).toBe('undo');
    expect(shortcutOf(k('Z', { ctrlKey: true, shiftKey: true }))).toBe('redo');
    expect(shortcutOf(k('y', { ctrlKey: true }))).toBe('redo');
    expect(shortcutOf(k('z'))).toBeNull();
  });
  it('card keys', () => {
    expect(shortcutOf(k('Delete'))).toBe('delete');
    expect(shortcutOf(k('Backspace'))).toBe('delete');
    expect(shortcutOf(k('Enter'))).toBe('edit');
    expect(shortcutOf(k('Escape'))).toBe('deselect');
    expect(shortcutOf(k('Delete', { shiftKey: true }))).toBeNull();
    expect(shortcutOf(k('Delete', { ctrlKey: true }))).toBeNull();
    expect(shortcutOf(k('a'))).toBeNull();
  });
  it('never while typing or with Alt', () => {
    expect(shortcutOf(k('z', { ctrlKey: true }), true)).toBeNull();
    expect(shortcutOf(k('Backspace'), true)).toBeNull();
    expect(shortcutOf(k('z', { ctrlKey: true, altKey: true }))).toBeNull();
  });
  it('knows what takes text', () => {
    expect(isTyping({ tagName: 'INPUT', type: 'text' } as unknown as EventTarget)).toBe(true);
    expect(isTyping({ tagName: 'INPUT', type: 'range' } as unknown as EventTarget)).toBe(false);
    expect(isTyping({ tagName: 'TEXTAREA' } as unknown as EventTarget)).toBe(true);
    expect(isTyping({ tagName: 'DIV', isContentEditable: true } as unknown as EventTarget)).toBe(true);
    expect(isTyping({ tagName: 'BUTTON' } as unknown as EventTarget)).toBe(false);
    expect(isTyping(null)).toBe(false);
  });
});
