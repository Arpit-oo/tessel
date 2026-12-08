import { describe, expect, it, vi } from 'vitest';
import { BUSY, CANT_UNDO, Editor, LOST, ops, targetOf } from './edit';
import type { ClientMsg } from './protocol';

function setup(snapRev = 3, canUndo = false) {
  const sent: ClientMsg[] = [];
  const errors: string[] = [];
  const link = { open: true };
  const ed = new Editor({
    send: (m) => { if (link.open) sent.push(m); return link.open; },
    onError: (m) => errors.push(m),
  });
  ed.onSnapshot(snapRev, canUndo);
  return { ed, sent, errors, link };
}

const home = targetOf({ profile: 'home', path: ['apps'] }, 'portrait');

/** Send `op`, answer it ok at `rev`, and deliver that snapshot. */
async function edited(ed: Editor, rev: number, canUndo = true) {
  const p = ed.sendEdit(ops.move(home, 'a', [rev % 3, 0]));
  ed.onResult({ ok: true, rev, can_undo: canUndo });
  await p;
  ed.onSnapshot(rev, canUndo);
}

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
    // The result came before the new snapshot: the next op already carries its rev once the
    // snapshot with that rev is in (ids may have changed).
    ed.onSnapshot(4, true);
    void ed.sendEdit(ops.resize(home, 'home/apps/a', [2, 1]));
    expect(sent[1]).toMatchObject({ t: 'edit', rev: 4, op: { op: 'resize', orientation: 'portrait', span: [2, 1] } });
    ed.onResult({ ok: true, rev: 5, can_undo: true });
    // Within one connection a snapshot from an older reload never takes the rev backwards.
    ed.onSnapshot(2, true);
    expect(ed.rev).toBe(5);
    ed.onSnapshot(6, true);
    expect(ed.rev).toBe(6);
    // Page ops carry only the page.
    expect(ops.forkPage('home')).toEqual({ op: 'fork_page', profile: 'home' });
    expect(ops.addPage('Games', true)).toEqual({ op: 'add_page', name: 'Games', device_only: true });
    expect(ops.setGrid(targetOf({ profile: 'p', path: [] }, 'landscape'), 6, 4)).toEqual({
      op: 'set_grid', profile: 'p', orientation: 'landscape', folder: [], cols: 6, rows: 4,
    });
  });

  it('rev_starts_again_after_a_reconnect', async () => {
    // The host keeps its rev in memory and counts from 1 after a restart (or another PC).
    const { ed, sent } = setup(8, true);
    await edited(ed, 9);
    expect(ed.rev).toBe(9);
    ed.disconnected();
    expect(ed.ready).toBe(false); // no snapshot from the new connection yet
    ed.onSnapshot(2, false);
    expect(ed.rev).toBe(2);
    void ed.sendEdit(ops.unplace(home, 'b'));
    expect(sent.at(-1)).toMatchObject({ t: 'edit', rev: 2 });
    // Undo / redo state belonged to the old connection.
    expect(ed.canRedo).toBe(false);
  });

  it('one_request_at_a_time', async () => {
    const { ed, sent, errors } = setup();
    const a = ed.sendEdit(ops.unplace(home, 'x'));
    expect(ed.ready).toBe(false);
    // Anything else while that is out is refused at once, never sent — answers can't shift.
    const b = await ed.sendEdit(ops.forkPage('home'), { quiet: true });
    expect(b).toMatchObject({ ok: false, msg: BUSY });
    expect((await ed.undo()).msg).toBe(BUSY);
    expect(sent).toHaveLength(1);
    expect(errors).toEqual([BUSY]); // the undo's (not quiet); the quiet one shows in its sheet
    ed.onResult({ ok: false, msg: 'Changed elsewhere — try again', can_undo: false });
    expect((await a).ok).toBe(false);
    expect(errors.at(-1)).toBe('Changed elsewhere — try again');
    expect(ed.ready).toBe(true);
    // Not ready again until the snapshot for an accepted edit's rev is in.
    const c = ed.sendEdit(ops.swap(home, 'x', 'y'));
    ed.onResult({ ok: true, rev: 9, can_undo: true });
    expect((await c).rev).toBe(9);
    expect(ed.ready).toBe(false);
    ed.onSnapshot(9, true);
    expect(ed.ready).toBe(true);
  });

  it('sending_while_disconnected_fails_fast', async () => {
    const { ed, sent, errors, link } = setup();
    link.open = false;
    const r = await ed.sendEdit(ops.deleteTile(home, 'a'));
    expect(r).toMatchObject({ ok: false, msg: LOST });
    expect(errors).toEqual([LOST]);
    // Nothing is left waiting: the next edit isn't blocked.
    expect(ed.ready).toBe(true);
    expect((await ed.sendEdit(ops.renamePage('home', 'H'), { quiet: true })).msg).toBe(LOST);
    expect(errors).toHaveLength(1);
    link.open = true;
    void ed.sendEdit(ops.deleteTile(home, 'a'));
    expect(sent).toHaveLength(1);
  });

  it('a_lost_connection_fails_waiting_edits', async () => {
    const { ed } = setup();
    const p = ed.sendEdit(ops.deleteTile(home, 'a'));
    ed.disconnected();
    expect(await p).toMatchObject({ ok: false, msg: LOST });
    ed.onSnapshot(1, false);
    expect(ed.ready).toBe(true);
  });

  it('undo_disabled_when_cannot', async () => {
    // The snapshot says whether this device has an edit to undo (even from an earlier session).
    expect(setup(3, true).ed.canUndo).toBe(true);
    const { ed, sent } = setup(3, false);
    const change = vi.fn();
    ed.onchange = change;
    expect(ed.canUndo).toBe(false);
    const p = ed.sendEdit(ops.move(home, 'a', [0, 0]));
    // Busy while an edit is in flight.
    expect(ed.canUndo).toBe(false);
    ed.onResult({ ok: true, rev: 4, can_undo: true });
    await p;
    expect(ed.canUndo).toBe(false); // snapshot not in yet
    ed.onSnapshot(4, true);
    expect(ed.canUndo).toBe(true);
    expect(change).toHaveBeenCalled();
    expect(ed.canRedo).toBe(false);
    const u = ed.undo();
    expect(sent.at(-1)).toEqual({ t: 'undo' });
    ed.onResult({ ok: true, rev: 5, can_undo: false });
    await u;
    ed.onSnapshot(5, false);
    expect(ed.canUndo).toBe(false);
    // Redo re-sends the undone op with the current rev.
    expect(ed.canRedo).toBe(true);
    const r = ed.redo();
    expect(sent.at(-1)).toEqual({ t: 'edit', rev: 5, op: { op: 'move', profile: 'home', orientation: 'portrait', folder: ['apps'], id: 'a', pos: [0, 0] } });
    ed.onResult({ ok: true, rev: 6, can_undo: true });
    await r;
    ed.onSnapshot(6, true);
    expect(ed.canRedo).toBe(false);
    expect(ed.canUndo).toBe(true);
  });

  it('a_refused_undo_drops_that_step_and_a_new_edit_clears_redo', async () => {
    const { ed, errors } = setup(1);
    await edited(ed, 2);
    await edited(ed, 3);
    const u = ed.undo();
    ed.onResult({ ok: false, msg: CANT_UNDO, can_undo: true });
    await u;
    expect(errors).toEqual([CANT_UNDO]);
    expect(ed.canRedo).toBe(false);
    const u2 = ed.undo();
    ed.onResult({ ok: true, rev: 4, can_undo: false });
    await u2;
    ed.onSnapshot(4, false);
    expect(ed.canRedo).toBe(true);
    // Leaving edit mode or the page forgets redo; so does a new edit.
    ed.clearRedo();
    expect(ed.canRedo).toBe(false);
    const u3 = ed.undo();
    ed.onResult({ ok: false, msg: 'Nothing to undo', can_undo: false });
    await u3;
    await edited(ed, 5);
    expect(ed.canRedo).toBe(false);
  });

  it('quiet_refusals_show_no_banner', async () => {
    const { ed, errors } = setup();
    const c = ed.sendEdit(ops.addPage('Home', false), { quiet: true });
    ed.onResult({ ok: false, msg: 'A page called Home exists', can_undo: false });
    expect((await c).msg).toBe('A page called Home exists');
    expect(errors).toEqual([]);
  });
});
