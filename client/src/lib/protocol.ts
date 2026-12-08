/** Wire types mirrored from the host (crates/tessel-host/src/protocol.rs, tessel-core snapshot.rs). */
import type { Has, PressKind } from './gesture';
import type { ProcRow, ProcSort } from './procs';

export type AccentFrom = 'manual' | 'wallpaper' | 'album_art';
export type TileStyleKind = 'glass' | 'solid' | 'outline' | 'minimal';
/** Fully resolved theme for this device (presets + global + device layers). */
export interface Theme {
  accent: string;
  accent_from: AccentFrom;
  /** Main text colour. */
  text: string;
  /** Secondary text colour. */
  muted: string;
  radius: number;
  gap: number;
  font: string;
  tile_style: TileStyleKind;
  tile_opacity: number;
  blur: number;
  labels: boolean;
  icon_scale: number;
  idle_minutes: number;
}
export type WallKind = 'none' | 'color' | 'gradient' | 'image' | 'live' | 'album_art';
export type LiveKind = 'aurora' | 'orbs' | 'grain';
export type Orientation = 'landscape' | 'portrait';
/** Fully resolved wallpaper for one orientation. `image` is a file name served by the host. */
export interface Wallpaper {
  kind: WallKind;
  live: LiveKind;
  color: string;
  gradient: string[];
  /** Gradient direction in degrees (CSS linear-gradient). */
  angle: number;
  image: string | null;
  dim: number;
  blur: number;
  saturation: number;
  parallax: boolean;
}
export interface WallpaperSet { landscape: Wallpaper; portrait: Wallpaper }
export type Scope = 'shared' | 'device';
/** `shared`: a shared page with this key exists (a device copy of it can go back to shared). */
export interface PageInfo { key: string; name: string; scope: Scope; shared: boolean }
export interface Grid { cols: number; rows: number }
export interface TileStyle {
  bg: string | null;
  fg: string | null;
  image: string | null;
  glass: boolean | null;
  accent: string | null;
}
export type WidgetKind =
  | { kind: 'now_playing' }
  /** `style`: dot matrix (default) or flip cards. Old configs' `flip_clock` arrive as `style: 'flip'`. */
  | { kind: 'clock'; style: ClockStyle; seconds: boolean; h24: boolean; date: boolean }
  | { kind: 'visualizer'; style: 'bars' | 'mirror' | 'radial' }
  | { kind: 'volume' }
  | { kind: 'gauge'; metric: 'cpu' | 'ram' | 'gpu' | 'gpu_temp' | 'net' }
  | { kind: 'timer'; minutes: number; mode: TimerMode };
export type ClockStyle = 'dot_matrix' | 'flip';
export type TimerMode = 'countdown' | 'stopwatch';
/**
 * A timer's live state (widget data of a timer tile or a clock card's `#timer` face). Countdown:
 * `remaining_s` of `total_s`; stopwatch: `elapsed_s`.
 */
export interface TimerData { remaining_s: number; total_s: number; running: boolean; mode?: TimerMode; elapsed_s?: number }

export interface TileView {
  id: string;
  pos: [number, number];
  span: [number, number];
  /** The tile's TOML `id`, if it has one. */
  key: string | null;
  label: string | null;
  icon: string | null;
  style: TileStyle | null;
  widget: WidgetKind | null;
  has: Has;
  /** The tile's actions in their TOML shape (`{ tap: { hotkey: "ctrl+b" } }`), for the card editor. */
  on: Record<string, unknown>;
  /** The tile opens a folder. */
  folder: boolean;
}

export interface Banner { level: string; text: string }

export interface LevelLayout { grid: Grid; tiles: TileView[] }
/** Tiles of the current level not placed in each orientation (editor tray). */
export interface Unplaced { landscape: TileView[]; portrait: TileView[] }

export interface Snapshot {
  theme: Theme;
  /** Landscape layout of placed tiles. */
  grid: Grid;
  tiles: TileView[];
  /** Portrait layout; null = transpose the landscape one. */
  portrait: LevelLayout | null;
  unplaced: Unplaced;
  wallpaper: WallpaperSet;
  profile: string;
  profile_name: string;
  scope: Scope;
  pages: PageInfo[];
  /** Config revision (bumped on every host reload). */
  rev: number;
  device_name: string;
  path: string[];
  locked: boolean;
  screen: 'deck' | 'agents';
  banners: Banner[];
  agents_badge: number;
  /** This device has an edit it could undo (the host keeps the history across sessions). */
  can_undo: boolean;
  server_time_ms: number;
  /** Keys more specific layers set for this device (Customise: "This device overrides this"). */
  overrides: Overrides;
  /** PC editor only: the paired devices it can view and edit as. */
  devices?: DeviceInfo[];
}
/** A device's screen (CSS px) as it last reported it, and its pixel ratio. */
export interface DeviceViewport { w: number; h: number; dpr: number }
/** A paired device in the PC editor's picker. */
export interface DeviceInfo { name: string; viewport: DeviceViewport | null }
/** Wallpaper keys a layer sets per orientation (base keys plus that orientation's sub-table). */
export interface OrientKeys { landscape: string[]; portrait: string[] }
export interface Overrides {
  /** Theme keys the device layer sets (all of them when it has a preset). */
  theme: string[];
  /** Wallpaper keys the device layer sets, its preset's default wallpaper included. */
  device_wallpaper: OrientKeys;
  /** Wallpaper keys this page sets. */
  page_wallpaper: OrientKeys;
}

export type SessionState = 'thinking' | 'tool' | 'waiting' | 'idle' | 'done';
export interface AgentSession {
  id: string;
  project: string;
  state: SessionState;
  tool?: string;
  last_tool: string | null;
  started_ms: number;
}
export interface Pending {
  req_id: string;
  session_id: string;
  project: string;
  tool: string;
  summary: string;
  /** The host cut the summary; Allow is disabled so nothing is approved unseen. */
  truncated: boolean;
  needs_hold: boolean;
  expires_at_ms: number;
  state: 'pending' | 'timed_out';
}

export type ServerMsg =
  | ({ t: 'snapshot' } & Snapshot)
  | { t: 'widget'; tile: string; data: unknown }
  | { t: 'agents'; sessions: AgentSession[]; pending: Pending[] }
  | { t: 'banner'; level: string; text: string }
  | { t: 'haptic'; pattern: string }
  | ({ t: 'edit_result' } & EditResult)
  /** Top processes, every second while this session's Processes sheet is open. */
  | { t: 'processes'; rows: ProcRow[] }
  /** Outcome of a `kill` (a banner says why). */
  | { t: 'kill_result'; pid: number; ok: boolean };

/** The level a tile op works on (crates/tessel-host/src/edit/mod.rs `Target`). */
export interface EditTarget { profile: string; orientation: Orientation; folder: string[] }
type At = { pos: [number, number] };
type Size = { span: [number, number] };
/** Editor op (wire: `{"op":"move", ...}`). Tile ids are snapshot ids. */
export type EditOp =
  | ({ op: 'move'; id: string } & EditTarget & At)
  | ({ op: 'resize'; id: string } & EditTarget & Size)
  | ({ op: 'swap'; a: string; b: string } & EditTarget)
  | ({ op: 'place'; id: string } & EditTarget & At & Size)
  | ({ op: 'unplace'; id: string } & EditTarget)
  | ({ op: 'add_tile'; tile: Record<string, unknown> } & EditTarget & At & Size)
  | ({ op: 'update_tile'; id: string; patch: Record<string, unknown> } & EditTarget)
  | ({ op: 'delete_tile'; id: string } & EditTarget)
  | ({ op: 'set_grid'; cols: number; rows: number } & EditTarget)
  | { op: 'add_page'; name: string; device_only: boolean }
  | { op: 'rename_page'; profile: string; name: string }
  | { op: 'delete_page'; profile: string }
  | { op: 'fork_page'; profile: string }
  | { op: 'unfork_page'; profile: string }
  | { op: 'set_theme'; scope: 'global' | 'device'; preset?: string; patch: Record<string, unknown> }
  | { op: 'set_wallpaper'; scope: 'global' | 'device' | 'page'; profile?: string; orientation?: Orientation; patch: Record<string, unknown> };

/** Reply to `edit` / `undo`. `rev`: config revision after a successful one. */
export interface EditResult { ok: boolean; msg?: string; rev?: number; can_undo: boolean }

export type NavCmd =
  | 'back'
  | 'toggle_lock'
  | { folder: string }
  | { profile: string }
  | { open_screen: 'agents' | 'deck' };

export type ClientMsg =
  | { t: 'press'; tile: string; kind: PressKind }
  | { t: 'nav'; cmd: NavCmd }
  | { t: 'visible'; widgets: string[] }
  | { t: 'agent_decision'; req_id: string; allow: boolean }
  | { t: 'slider'; tile: string; value: number }
  | { t: 'edit'; rev: number; op: EditOp }
  | { t: 'undo' }
  /** Processes sheet opened / re-sorted (`open: true`) or closed. */
  | { t: 'processes'; open: boolean; sort?: ProcSort }
  /**
   * End task on the process the row showed: `name` must still match what runs at `pid` (PIDs are
   * reused). Refused for protected processes; answered with a banner and a `kill_result`.
   */
  | { t: 'kill'; pid: number; name: string }
  /** PC editor: view and edit as this paired device (`null` = shared, no device layer). */
  | { t: 'as_device'; name: string | null }
  /** This device's screen (on connect and resize), for the PC editor's preview. */
  | ({ t: 'viewport' } & DeviceViewport);
