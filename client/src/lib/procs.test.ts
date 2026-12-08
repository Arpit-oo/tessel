import { describe, expect, it } from 'vitest';
import { ENDING_MS, endingPrune, endingReply, endingStart, formatMb, gaugeTop, sheetSort, sortRows, topLine, type ProcRow } from './procs';

const row = (pid: number, name: string, cpu: number, ram_mb: number, gpu: number): ProcRow => ({ pid, name, cpu, ram_mb, gpu, protected: false });

describe('procs', () => {
  it('top_line_format', () => {
    expect(topLine('cpu', [{ name: 'chrome.exe', pid: 1234, value: 38.4 }])).toEqual({ text: 'chrome.exe · 38%', pid: 1234 });
    expect(topLine('gpu', [{ name: 'game.exe', pid: 9, value: 71.6 }])?.text).toBe('game.exe · 72%');
    expect(topLine('gpu_temp', [{ name: 'game.exe', pid: 9, value: 71.6 }])?.text).toBe('game.exe · 72%');
    expect(topLine('ram', [{ name: 'Code.exe', pid: 5, value: 1536 }])?.text).toBe('Code.exe · 1.5 GB');
    expect(topLine('ram', [{ name: 'a.exe', pid: 5, value: 850.4 }])?.text).toBe('a.exe · 850 MB');
    expect(topLine('cpu', [])).toBeNull();
    expect(topLine('cpu', undefined)).toBeNull();
    expect(topLine('net', [{ name: 'a.exe', pid: 1, value: 3 }])).toBeNull();
    // Tiny readings still say something.
    expect(topLine('cpu', [{ name: 'idle.exe', pid: 1, value: 0.3 }])?.text).toBe('idle.exe · <1%');
  });

  it('formats memory', () => {
    expect(formatMb(0)).toBe('0 MB');
    expect(formatMb(999.6)).toBe('1.0 GB');
    expect(formatMb(10_240)).toBe('10 GB');
  });

  it('picks the top list for the metric', () => {
    const top = { cpu: [{ name: 'a', pid: 1, value: 2 }], ram: [], gpu: [{ name: 'g', pid: 3, value: 50 }] };
    expect(gaugeTop('cpu', { top })).toEqual(top.cpu);
    expect(gaugeTop('gpu_temp', { top })).toEqual(top.gpu);
    expect(gaugeTop('net', { top })).toBeUndefined();
    expect(gaugeTop('cpu', { cpu: 3 })).toBeUndefined(); // an older host
    expect(gaugeTop('cpu', { top: { cpu: 'junk' } })).toBeUndefined();
  });

  it('sheet sorts by the tapped metric', () => {
    expect(sheetSort('cpu')).toBe('cpu');
    expect(sheetSort('ram')).toBe('ram');
    expect(sheetSort('gpu')).toBe('gpu');
    expect(sheetSort('gpu_temp')).toBe('gpu');
    expect(sheetSort('net')).toBe('cpu');
  });

  it('sorts rows descending, ties by the other metrics, then name', () => {
    const rows = [row(1, 'b', 5, 10, 0), row(2, 'a', 5, 300, 9), row(3, 'c', 40, 20, 1)];
    expect(sortRows(rows, 'cpu').map((r) => r.pid)).toEqual([3, 2, 1]);
    expect(sortRows(rows, 'ram').map((r) => r.pid)).toEqual([2, 3, 1]);
    expect(sortRows(rows, 'gpu').map((r) => r.pid)).toEqual([2, 3, 1]);
    expect(rows.map((r) => r.pid)).toEqual([1, 2, 3]); // input untouched
    // Idle on the GPU: CPU decides, then RAM, then the name.
    const idle = [row(1, 'a', 0, 10, 0), row(2, 'z', 9, 5, 0), row(3, 'm', 0, 80, 0), row(4, 'b', 0, 10, 0)];
    expect(sortRows(idle, 'gpu').map((r) => r.pid)).toEqual([2, 3, 1, 4]);
  });

  it('ending_clears_on_refusal_or_after_fallback', () => {
    let e = endingStart({}, 42, 1000);
    e = endingStart(e, 7, 1000);
    expect(e).toEqual({ 42: 1000 + ENDING_MS, 7: 1000 + ENDING_MS });
    // Refused (access denied, protected, gone): the row is usable again at once.
    expect(endingReply(e, 42, false)).toEqual({ 7: 1000 + ENDING_MS });
    // Ended: keep "Ending…" until the row leaves the list.
    expect(endingReply(e, 42, true)).toBe(e);
    expect(endingReply(e, 99, false)).toBe(e);
    const listed = new Set([42, 7]);
    expect(endingPrune(e, listed, 2000)).toBe(e);
    expect(endingPrune(e, new Set([7]), 2000)).toEqual({ 7: 1000 + ENDING_MS });
    // No reply ever came: lapses after ENDING_MS.
    expect(endingPrune(e, listed, 1000 + ENDING_MS)).toEqual({});
  });
});
