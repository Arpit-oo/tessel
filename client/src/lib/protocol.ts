/** Wire types mirrored from the host (crates/tessel-host/src/protocol.rs, tessel-core snapshot.rs). */
import type { Has, PressKind } from './gesture';

export interface Theme { accent: string; radius: number; gap: number; font: string; idle_minutes: number }
export interface Grid { cols: number; rows: number }
export interface TileStyle { bg: string | null; fg: string | null }
export type WidgetKind =
  | { kind: 'now_playing' }
  | { kind: 'flip_clock'; seconds: boolean; h24: boolean }
  | { kind: 'visualizer'; style: 'bars' | 'mirror' | 'radial' }
  | { kind: 'volume' }
  | { kind: 'gauge'; metric: 'cpu' | 'ram' | 'gpu' | 'gpu_temp' | 'net' }
  | { kind: 'timer'; minutes: number };

export interface TileView {
  id: string;
  pos: [number, number];
  span: [number, number];
  label: string | null;
  icon: string | null;
  style: TileStyle | null;
  widget: WidgetKind | null;
  has: Has;
}

export interface Banner { level: string; text: string }

export interface Snapshot {
  theme: Theme;
  grid: Grid;
  tiles: TileView[];
  profile: string;
  profile_name: string;
  path: string[];
  locked: boolean;
  screen: 'deck' | 'agents';
  banners: Banner[];
  agents_badge: number;
  server_time_ms: number;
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
  | { t: 'haptic'; pattern: string };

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
  | { t: 'slider'; tile: string; value: number };
