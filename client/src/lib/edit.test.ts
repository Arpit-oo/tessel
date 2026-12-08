import { describe, expect, it, vi } from 'vitest';
import { Editor, ops, targetOf, CANT_UNDO } from './edit';
import type { ClientMsg } from './protocol';

function setup(snapRev = 3) {
  const sent: ClientMsg[] = [];
  const errors: string[] = [];
  const ed = new Editor({ send: (m) => sent.push(m), onError: (m) => errors.push(m) });
  ed.onSnapshot(snapRev);
  return { ed, sent, errors };
}

const home = targetOf({ profile: 'home', path: ['apps'] }, 'portrait');

describe('edit', () => {
  it('ops_carry_rev_and_orientation', async () => {
    const { ed, sent } = setup(3);
    const p = ed.sendEdit(ops.move(home, 'home/apps/a', [1, 2]));
    expect(sent[0]).toEqual({
      t: 'edit',
      rev: 3,
      op: { op: 'move', profile: 'home', orientation: 'portrait', folder: ['apps'], id: 'home/apps/a', pos: [1, 2] },
    });
    ed.onResult({ ok: true, rev: 4, can_undo: true });
    expect(await p).toEqual({ ok: true, rev: 4, can_undo: true });
    // The result came before the new snapshot: the next edit already uses its rev.
    void ed.sendEdit(ops.resize(home, 'home/apps/a', [2, 1]));
    expect(sent[1]).toMatchObject({ t: 'edit', rev: 4, op: { op: 'resize', orientation: 'portrait', span: [2, 1] } });
    // A snapshot from an older reload never takes the rev backwards; a newer one moves it on.
    ed.onSnapshot(2);
    expect(ed.rev).toBe(4);
    ed.onSnapshot(6);
    expect(ed.rev).toBe(6);
    // Page ops carry only the page.
    expect(ops.forkPage('home')).toEqual({ op: 'fork_page', profile: 'home' });
    expect(ops.addPage('Games', true)).toEqual({ op: 'add_page', name: 'Games', device_only: true });
    expect(ops.setGrid(targetOf({ profile: 'p', path: [] }, 'landscape'), 6, 4)).toEqual({
      op: 'set_grid', profile: 'p', orientation: 'landscape', folder: [], cols: 6, rows: 4,
    });
  });

  it('results_resolve_in_order_and_failures_show_the_message', async () => {
    const { ed, errors } = setup();
    const a = ed.sendEdit(ops.unplace(home, 'x'));
    const b = ed.sendEdit(ops.swap(home, 'x', 'y'));
    expect(ed.ready).toBe(false);
    ed.onResult({ ok: false, msg: 'Changed elsewhere — try again', can_undo: false });
    ed.onResult({ ok: true, rev: 9, can_undo: true });
    expect((await a).ok).toBe(false);
    expect((await b).rev).toBe(9);
    expect(errors).toEqual(['Changed elsewhere — try again']);
    // A sheet that shows the refusal itself asks for no banner.
    const c = ed.sendEdit(ops.addPage('Home', false), { quiet: true });
    ed.onResult({ ok: false, msg: 'A page called Home exists', can_undo: true });
    expect((await c).msg).toBe('A page called Home exists');
    expect(errors).toHaveLength(1);
    // Not ready until the snapshot for rev 9 is in (tile ids may have changed).
    expect(ed.ready).toBe(false);
    ed.onSnapshot(9);
    expect(ed.ready).toBe(true);
  });

  it('undo_disabled_when_cannot', async () => {
    const { ed, sent } = setup();
    const change = vi.fn();
    ed.onchange = change;
    // Unknown at first (the host may hold edits from an earlier session): Undo is offered.
    expect(ed.canUndo).toBe(true);
    const p = ed.sendEdit(ops.move(home, 'a', [0, 0]));
    // Busy while an edit is in flight.
    expect(ed.canUndo).toBe(false);
    ed.onResult({ ok: true, rev: 4, can_undo: false });
    await p;
    ed.onSnapshot(4);
    expect(ed.canUndo).toBe(false);
    expect(change).toHaveBeenCalled();
    // The host says there is something to undo → enabled; undo sends `{t:"undo"}`.
    const q = ed.sendEdit(ops.move(home, 'a', [1, 0]));
    ed.onResult({ ok: true, rev: 5, can_undo: true });
    await q;
    ed.onSnapshot(5);
    expect(ed.canUndo).toBe(true);
    expect(ed.canRedo).toBe(false);
    const u = ed.undo();
    expect(sent.at(-1)).toEqual({ t: 'undo' });
    ed.onResult({ ok: true, rev: 6, can_undo: false });
    await u;
    ed.onSnapshot(6);
    expect(ed.canUndo).toBe(false);
    // Redo re-sends the undone op with the current rev.
    expect(ed.canRedo).toBe(true);
    const r = ed.redo();
    expect(sent.at(-1)).toEqual({ t: 'edit', rev: 6, op: { op: 'move', profile: 'home', orientation: 'portrait', folder: ['apps'], id: 'a', pos: [1, 0] } });
    ed.onResult({ ok: true, rev: 7, can_undo: true });
    await r;
    ed.onSnapshot(7);
    expect(ed.canRedo).toBe(false);
    expect(ed.canUndo).toBe(true);
  });

  it('a_refused_undo_drops_that_step_and_a_new_edit_clears_redo', async () => {
    const { ed, errors } = setup(1);
    for (const [i, x] of [[2, 1], [3, 2]] as const) {
      const p = ed.sendEdit(ops.move(home, 'a', [x, 0]));
      ed.onResult({ ok: true, rev: i, can_undo: true });
      await p;
      ed.onSnapshot(i);
    }
    const u = ed.undo();
    ed.onResult({ ok: false, msg: CANT_UNDO, can_undo: true });
    await u;
    expect(errors).toEqual([CANT_UNDO]);
    expect(ed.canRedo).toBe(false);
    const u2 = ed.undo();
    ed.onResult({ ok: true, rev: 4, can_undo: false });
    await u2;
    ed.onSnapshot(4);
    expect(ed.canRedo).toBe(true);
    const p = ed.sendEdit(ops.move(home, 'b', [0, 1]));
    ed.onResult({ ok: true, rev: 5, can_undo: true });
    await p;
    expect(ed.canRedo).toBe(false);
  });

  it('a_lost_connection_fails_waiting_edits', async () => {
    const { ed } = setup();
    const p = ed.sendEdit(ops.deleteTile(home, 'a'));
    ed.disconnected();
    expect(await p).toMatchObject({ ok: false });
    expect(ed.ready).toBe(true);
  });
});
