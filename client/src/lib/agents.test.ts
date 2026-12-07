import { describe, expect, it } from 'vitest';
import { allowButton } from './agents';

const base = { needs_hold: true, truncated: false };

describe('allowButton', () => {
  it('disables_allow_when_truncated', () => {
    expect(allowButton({ ...base, truncated: true }, undefined)).toEqual({ label: 'Too long — approve in terminal', blocked: true });
  });
  it('normal labels', () => {
    expect(allowButton(base, undefined)).toEqual({ label: 'Hold to allow', blocked: false });
    expect(allowButton({ ...base, needs_hold: false }, undefined)).toEqual({ label: 'Allow', blocked: false });
    expect(allowButton(base, 'allow')).toEqual({ label: 'Allowed', blocked: false });
  });
});
