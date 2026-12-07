/** Host clock helpers. `offset` = host time − local time, from `snapshot.server_time_ms`. */
export const PERMISSION_TIMEOUT_MS = 20_000;

export function hostNow(offset: number): number {
  return Date.now() + offset;
}

/** "42s", "3m 05s", "1h 12m". */
export function formatElapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${String(s % 60).padStart(2, '0')}s`;
  return `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, '0')}m`;
}
