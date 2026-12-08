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
const LOST = 'Lost the connection to your PC — try again';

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

export class Editor {
  private snapRev = 0;
  private resultRev = 0;
  private waiting: Waiting[] = [];
  /** `null` = not told yet (the host may hold edits from an earlier session). */
  private hostCanUndo: boolean | null = null;
  /** Edits made this session that an undo would take back, newest last. */
  private done: EditOp[] = [];
  private undone: EditOp[] = [];
  /** Called after every state change (for a reactive mirror). */
  onchange: (() => void) | null = null;

  constructor(private opts: { send: (m: ClientMsg) => void; onError: (msg: string) => void }) {}

  get rev(): number {
    return Math.max(this.snapRev, this.resultRev);
  }

  /** No edit in flight and the snapshot after the last one has arrived. */
  get ready(): boolean {
    return this.waiting.length === 0 && this.snapRev >= this.resultRev;
  }

  get canUndo(): boolean {
    return this.ready && this.hostCanUndo !== false;
  }

  get canRedo(): boolean {
    return this.ready && this.undone.length > 0;
  }

  /** Has the snapshot for revision `rev` (a result's) arrived? */
  hasSnapshot(rev: number | undefined): boolean {
    return rev == null || this.snapRev >= rev;
  }

  onSnapshot(rev: number): void {
    if (rev > this.snapRev) this.snapRev = rev;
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

  /** The socket closed: what was waiting will never be answered. */
  disconnected(): void {
    const w = this.waiting;
    this.waiting = [];
    // A reconnect brings a fresh snapshot; don't wait for one from before.
    this.resultRev = Math.min(this.resultRev, this.snapRev);
    for (const x of w) x.resolve({ ok: false, msg: LOST, can_undo: this.hostCanUndo ?? true });
    this.onchange?.();
  }

  private request(m: ClientMsg, kind: Waiting['kind'], op: EditOp | null, quiet = false): Promise<EditResult> {
    return new Promise((resolve) => {
      this.waiting.push({ resolve, kind, op, quiet });
      this.opts.send(m);
      this.onchange?.();
    });
  }

  /** Send `op` at the current rev. A refusal shows its message as a banner unless `quiet`. */
  sendEdit(op: EditOp, opts: { quiet?: boolean } = {}): Promise<EditResult> {
    return this.request({ t: 'edit', rev: this.rev, op }, 'edit', op, opts.quiet);
  }

  undo(): Promise<EditResult> {
    return this.request({ t: 'undo' }, 'undo', null);
  }

  redo(): Promise<EditResult> {
    const op = this.undone.pop();
    if (!op) return Promise.resolve({ ok: false, msg: 'Nothing to redo', can_undo: this.hostCanUndo ?? true });
    return this.request({ t: 'edit', rev: this.rev, op }, 'redo', op);
  }
}
