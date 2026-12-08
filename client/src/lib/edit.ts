/**
 * Editor ops (wire shapes from crates/tessel-host/src/edit/mod.rs) and the edit session: sends
 * `{t:"edit", rev, op}` / `{t:"undo"}`, matches each `edit_result` to its request (the host
 * answers in order on the socket), keeps the config revision to send, Undo/Redo state, and
 * whether a new edit may start.
 *
 * Rev: the max of the latest snapshot's and the latest result's (the new snapshot may come
 * before or after the result). Ready: nothing in flight and the snapshot for the last result is
 * in — tile ids can change with an edit (the host gives a card an `id` the first time it moves),
 * so the next op must address the cards as the new snapshot names them.
 */
import type { ClientMsg, EditOp, EditResult, EditTarget, Orientation, Snapshot } from './protocol';

export type { EditOp, EditResult, EditTarget };

/** Host reply when this device's last edit was changed since (by hand or by another device). */
export const CANT_UNDO = "Changed elsewhere — can't undo";
const NOTHING_TO_UNDO = 'Nothing to undo';
export const LOST = 'Not connected to your PC — try again';
export const BUSY = 'Still saving your last change — try again';

export function targetOf(snap: Pick<Snapshot, 'profile' | 'path'>, orientation: Orientation): EditTarget {
  return { profile: snap.profile, orientation, folder: [...snap.path] };
}

type Pos = [number, number];

/**
 * What edit mode asks the card editor (Task 7) to open: a new card for an empty cell of the
 * layout on screen, or an existing card by snapshot id.
 */
export type CardRequest = { mode: 'new'; pos: Pos } | { mode: 'edit'; id: string };

/** Op builders. Tile ids are snapshot ids. */
export const ops = {
  move: (t: EditTarget, id: string, pos: Pos): EditOp => ({ op: 'move', ...t, id, pos }),
  resize: (t: EditTarget, id: string, span: Pos): EditOp => ({ op: 'resize', ...t, id, span }),
  swap: (t: EditTarget, a: string, b: string): EditOp => ({ op: 'swap', ...t, a, b }),
  place: (t: EditTarget, id: string, pos: Pos, span: Pos): EditOp => ({ op: 'place', ...t, id, pos, span }),
  unplace: (t: EditTarget, id: string): EditOp => ({ op: 'unplace', ...t, id }),
  addTile: (t: EditTarget, tile: Record<string, unknown>, pos: Pos, span: Pos): EditOp => ({ op: 'add_tile', ...t, tile, pos, span }),
  /** `patch`: changed fields only; `null` removes one. */
  updateTile: (t: EditTarget, id: string, patch: Record<string, unknown>): EditOp => ({ op: 'update_tile', ...t, id, patch }),
  deleteTile: (t: EditTarget, id: string): EditOp => ({ op: 'delete_tile', ...t, id }),
  setGrid: (t: EditTarget, cols: number, rows: number): EditOp => ({ op: 'set_grid', ...t, cols, rows }),
  addPage: (name: string, deviceOnly: boolean): EditOp => ({ op: 'add_page', name, device_only: deviceOnly }),
  renamePage: (profile: string, name: string): EditOp => ({ op: 'rename_page', profile, name }),
  deletePage: (profile: string): EditOp => ({ op: 'delete_page', profile }),
  forkPage: (profile: string): EditOp => ({ op: 'fork_page', profile }),
  unforkPage: (profile: string): EditOp => ({ op: 'unfork_page', profile }),
};

interface Waiting {
  resolve: (r: EditResult) => void;
  /** The op to remember for redo/undo bookkeeping. */
  kind: 'edit' | 'undo' | 'redo';
  op: EditOp | null;
  /** The caller shows a refusal itself (inside a sheet), so no banner. */
  quiet: boolean;
}

/**
 * One request at a time: every edit path (drags, steppers, page sheets, undo) goes through
 * `request`, which refuses at once while another is in flight or its snapshot is pending, and
 * when the socket can't take the message — so an answer always belongs to the request it resolves.
 */
export class Editor {
  /** Revisions are per connection: the host counts from 1 again after a restart. */
  private snapRev = 0;
  private resultRev = 0;
  private waiting: Waiting[] = [];
  /** From the snapshot and every result: this device has an edit it could undo. */
  private hostCanUndo = false;
  /** Edits made on this connection that an undo would take back, newest last. */
  private done: EditOp[] = [];
  private undone: EditOp[] = [];
  /** Called after every state change (for a reactive mirror). */
  onchange: (() => void) | null = null;

  /** `send` returns false when the socket is not open (the message went nowhere). */
  constructor(private opts: { send: (m: ClientMsg) => boolean; onError: (msg: string) => void }) {}

  get rev(): number {
    return Math.max(this.snapRev, this.resultRev);
  }

  /** A snapshot is in, nothing is in flight, and the snapshot after the last edit has arrived. */
  get ready(): boolean {
    return this.snapRev > 0 && this.waiting.length === 0 && this.snapRev >= this.resultRev;
  }

  get canUndo(): boolean {
    return this.ready && this.hostCanUndo;
  }

  get canRedo(): boolean {
    return this.ready && this.undone.length > 0;
  }

  /** Has the snapshot for revision `rev` (a result's) arrived? */
  hasSnapshot(rev: number | undefined): boolean {
    return rev == null || this.snapRev >= rev;
  }

  onSnapshot(rev: number, canUndo: boolean): void {
    if (rev > this.snapRev) this.snapRev = rev;
    this.hostCanUndo = canUndo;
    this.onchange?.();
  }

  onResult(r: EditResult): void {
    const w = this.waiting.shift();
    this.hostCanUndo = r.can_undo;
    if (r.ok && r.rev != null && r.rev > this.resultRev) this.resultRev = r.rev;
    if (w) {
      if (r.ok) {
        if (w.kind === 'edit') { this.done.push(w.op!); this.undone = []; }
        else if (w.kind === 'redo') this.done.push(w.op!);
        else { const op = this.done.pop(); if (op) this.undone.push(op); }
      } else if (w.kind === 'undo') {
        // The host dropped that step (changed since) or has none: so do we.
        if (r.msg === CANT_UNDO) this.done.pop();
        else if (r.msg === NOTHING_TO_UNDO) this.done = [];
      }
    }
    if (!r.ok && r.msg && !w?.quiet) this.opts.onError(r.msg);
    this.onchange?.();
    w?.resolve(r);
  }

  /**
   * The connection changed (closed, or a new one opened): nothing sent before will be answered,
   * and the next snapshot starts the revision again (a restarted host counts from 1). Redo goes
   * too — it re-sends ops against a config that may have moved on.
   */
  disconnected(): void {
    const w = this.waiting;
    this.waiting = [];
    this.snapRev = 0;
    this.resultRev = 0;
    this.hostCanUndo = false;
    this.done = [];
    this.undone = [];
    for (const x of w) x.resolve({ ok: false, msg: LOST, can_undo: false });
    this.onchange?.();
  }

  /** Leaving edit mode or the page: redo would re-send an op for somewhere else. */
  clearRedo(): void {
    if (this.undone.length === 0) return;
    this.undone = [];
    this.onchange?.();
  }

  private fail(msg: string, quiet: boolean): Promise<EditResult> {
    if (!quiet) this.opts.onError(msg);
    return Promise.resolve({ ok: false, msg, can_undo: this.hostCanUndo });
  }

  private request(m: ClientMsg, kind: Waiting['kind'], op: EditOp | null, quiet = false): Promise<EditResult> {
    if (!this.ready) return this.fail(this.snapRev === 0 ? LOST : BUSY, quiet);
    if (!this.opts.send(m)) return this.fail(LOST, quiet);
    return new Promise((resolve) => {
      this.waiting.push({ resolve, kind, op, quiet });
      this.onchange?.();
    });
  }

  /** Send `op` at the current rev. A refusal shows its message as a banner unless `quiet`. */
  sendEdit(op: EditOp, opts: { quiet?: boolean } = {}): Promise<EditResult> {
    return this.request({ t: 'edit', rev: this.rev, op }, 'edit', op, opts.quiet);
  }

  /** Undo this device's latest edit. `quiet`: the caller shows a refusal itself. */
  undo(opts: { quiet?: boolean } = {}): Promise<EditResult> {
    return this.request({ t: 'undo' }, 'undo', null, opts.quiet);
  }

  redo(): Promise<EditResult> {
    const op = this.undone.at(-1);
    if (!op) return this.fail('Nothing to redo', false);
    const p = this.request({ t: 'edit', rev: this.rev, op }, 'redo', op);
    // Only a redo that went out leaves the stack (a refused-before-sending one can be retried).
    if (this.waiting.at(-1)?.op === op) this.undone.pop();
    return p;
  }
}
