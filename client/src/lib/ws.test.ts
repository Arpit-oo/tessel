import { describe, expect, it } from 'vitest';
import { backoffMs } from './ws';

describe('reconnect backoff', () => {
  it('starts at 500 ms, doubles, caps at 5 s', () => {
    expect([0, 1, 2, 3, 4, 5, 50].map(backoffMs)).toEqual([500, 1000, 2000, 4000, 5000, 5000, 5000]);
  });
});
