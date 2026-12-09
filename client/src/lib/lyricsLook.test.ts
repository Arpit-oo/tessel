import { describe, expect, it } from 'vitest';
import { LyricsLookSaver } from './lyricsLook';
import type { EditOp, EditResult, LyricsLook } from './protocol';

const BASE: LyricsLook = { style: 'fisheye', font: 'jakarta', background: 'auto', glow: 'music' };

function rig() {
  const sent: EditOp[] = [];
  const answers: ((r: EditResult) => void)[] = [];
  let ready = true;
  let snapRev = 1;
  const errors: string[] = [];
  const s = new LyricsLookSaver({
    send: (op) => { sent.push(op); ready = false; return new Promise((res) => answers.push(res)); },
    ready: () => ready,
    hasSnapshot: (rev) => rev == null || snapRev >= rev,
    onError: (m) => errors.push(m),
  });
  const answer = async (r: EditResult) => { ready = true; answers.shift()!(r); await Promise.resolve(); await Promise.resolve(); };
  return { s, sent, answer, errors, snap: (rev: number) => { snapRev = rev; s.kick(); } };
}

describe('LyricsLookSaver', () => {
  it('shows a pick at once and keeps it until the snapshot has it', async () => {
    const r = rig();
    r.s.pick({ style: 'chat' });
    expect(r.s.apply(BASE).style).toBe('chat');
    expect(r.sent).toEqual([{ op: 'set_lyrics', patch: { style: 'chat' } }]);
    await r.answer({ ok: true, rev: 2, can_undo: true });
    expect(r.s.apply(BASE).style).toBe('chat'); // snapshot 2 not in yet
    r.snap(2);
    expect(r.s.apply(BASE).style).toBe('fisheye'); // the snapshot (BASE here) is the truth now
  });
  it('picks during a save wait and go together', async () => {
    const r = rig();
    r.s.pick({ style: 'chat' });
    r.s.pick({ font: 'serif' });
    r.s.pick({ glow: 'none' });
    expect(r.sent.length).toBe(1);
    await r.answer({ ok: true, rev: 2, can_undo: true });
    expect(r.sent[1]).toEqual({ op: 'set_lyrics', patch: { font: 'serif', glow: 'none' } });
    expect(r.s.apply(BASE)).toEqual({ style: 'chat', font: 'serif', background: 'auto', glow: 'none' });
  });
  it('a refused save reverts and reports', async () => {
    const r = rig();
    r.s.pick({ style: 'brat' });
    await r.answer({ ok: false, msg: 'nope', can_undo: false });
    expect(r.errors).toEqual(['nope']);
    expect(r.s.apply(BASE).style).toBe('fisheye');
  });
});
