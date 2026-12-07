import type { Pending } from './protocol';

/** Allow button label and whether it is blocked. A truncated summary can't be approved blind. */
export function allowButton(
  p: Pick<Pending, 'needs_hold' | 'truncated'>,
  decided: 'allow' | 'deny' | undefined,
): { label: string; blocked: boolean } {
  if (p.truncated) return { label: 'Too long — approve in terminal', blocked: true };
  return { label: decided === 'allow' ? 'Allowed' : p.needs_hold ? 'Hold to allow' : 'Allow', blocked: false };
}
