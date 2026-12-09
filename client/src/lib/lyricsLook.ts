/**
 * Saving this device's lyrics look (`set_lyrics`, one key or more at a time) through the editor,
 * which takes one request at a time: picks made while a save is out wait and go together, and
 * the picked look shows at once (overlay) until the snapshot carrying it arrives.
 */
import type { EditOp, EditResult, LyricsLook } from './protocol';

export type LookPatch = Partial<LyricsLook>;

export class LyricsLookSaver {
  #pending: LookPatch = {};
  #inflight: LookPatch | null = null;
  /** Saved; shown until the snapshot of `rev` is in. */
  #landed: { patch: LookPatch; rev: number | undefined } | null = null;
  onchange: (() => void) | null = null;

  constructor(
    private o: {
      send: (op: EditOp) => Promise<EditResult>;
      ready: () => boolean;
      hasSnapshot: (rev: number | undefined) => boolean;
      onError: (msg: string) => void;
    },
  ) {}

  /** The look with every unsaved or not-yet-confirmed pick over it. */
  apply(look: LyricsLook): LyricsLook {
    return { ...look, ...(this.#landed?.patch ?? {}), ...(this.#inflight ?? {}), ...this.#pending };
  }

  pick(p: LookPatch) {
    this.#pending = { ...this.#pending, ...p };
    this.onchange?.();
    this.kick();
  }

  /** A new snapshot or a free editor: drop what's confirmed, send what waits. */
  kick() {
    if (this.#landed && this.o.hasSnapshot(this.#landed.rev)) {
      this.#landed = null;
      this.onchange?.();
    }
    if (this.#inflight || Object.keys(this.#pending).length === 0 || !this.o.ready()) return;
    const patch = this.#pending;
    this.#pending = {};
    this.#inflight = patch;
    void this.o.send({ op: 'set_lyrics', patch }).then((r) => {
      this.#inflight = null;
      if (r.ok) this.#landed = { patch: { ...(this.#landed?.patch ?? {}), ...patch }, rev: r.rev };
      else this.o.onError(r.msg ?? 'Couldn’t save the lyrics look.');
      this.onchange?.();
      this.kick();
    });
  }
}
