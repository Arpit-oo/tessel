import { describe, expect, it } from 'vitest';
import { pascal } from './icons';
import { formatElapsed } from './time';

describe('helpers', () => {
  it('maps lucide names to export names', () => {
    expect(pascal('arrow-left')).toBe('ArrowLeft');
    expect(pascal('house')).toBe('House');
    expect(pascal('skip_forward')).toBe('SkipForward');
  });
  it('formats elapsed time', () => {
    expect(formatElapsed(42_400)).toBe('42s');
    expect(formatElapsed(185_000)).toBe('3m 05s');
    expect(formatElapsed(4_320_000)).toBe('1h 12m');
    expect(formatElapsed(-5)).toBe('0s');
  });
});
