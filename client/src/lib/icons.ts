/**
 * Lucide icons, bundled offline. Chrome icons are imported one by one; config icons (any Lucide
 * name, e.g. "arrow-left") come from a lazily loaded chunk holding the full set.
 */
import Bot from 'lucide/dist/esm/icons/bot.mjs';
import House from 'lucide/dist/esm/icons/house.mjs';
import Lock from 'lucide/dist/esm/icons/lock.mjs';
import X from 'lucide/dist/esm/icons/x.mjs';
import ChevronRight from 'lucide/dist/esm/icons/chevron-right.mjs';
import ChevronLeft from 'lucide/dist/esm/icons/chevron-left.mjs';
import Terminal from 'lucide/dist/esm/icons/terminal.mjs';
import ShieldAlert from 'lucide/dist/esm/icons/shield-exclamation-point.mjs';
import Check from 'lucide/dist/esm/icons/check.mjs';
import CircleAlert from 'lucide/dist/esm/icons/circle-exclamation-point.mjs';
import TriangleAlert from 'lucide/dist/esm/icons/triangle-exclamation-point.mjs';
import Info from 'lucide/dist/esm/icons/info.mjs';
import WifiOff from 'lucide/dist/esm/icons/wifi-off.mjs';
import Clock from 'lucide/dist/esm/icons/clock.mjs';
import Music from 'lucide/dist/esm/icons/eighth-notes.mjs';
import AudioLines from 'lucide/dist/esm/icons/audio-lines.mjs';
import Volume2 from 'lucide/dist/esm/icons/volume-2.mjs';
import Gauge from 'lucide/dist/esm/icons/gauge.mjs';
import Timer from 'lucide/dist/esm/icons/timer.mjs';
import Square from 'lucide/dist/esm/icons/square.mjs';
import Volume1 from 'lucide/dist/esm/icons/volume-1.mjs';
import VolumeX from 'lucide/dist/esm/icons/volume-x.mjs';
import Cpu from 'lucide/dist/esm/icons/cpu.mjs';
import MemoryStick from 'lucide/dist/esm/icons/memory-stick.mjs';
import Microchip from 'lucide/dist/esm/icons/microchip.mjs';
import Thermometer from 'lucide/dist/esm/icons/thermometer.mjs';
import ArrowDownUp from 'lucide/dist/esm/icons/arrow-down-up.mjs';
import ScanQrCode from 'lucide/dist/esm/icons/scan-qr-code.mjs';
import Usb from 'lucide/dist/esm/icons/usb.mjs';
import Bluetooth from 'lucide/dist/esm/icons/bluetooth.mjs';
import Monitor from 'lucide/dist/esm/icons/monitor.mjs';
import Settings from 'lucide/dist/esm/icons/settings.mjs';
import ArrowLeftRight from 'lucide/dist/esm/icons/arrow-left-right.mjs';
import LogOut from 'lucide/dist/esm/icons/log-out.mjs';
import Pencil from 'lucide/dist/esm/icons/pencil.mjs';
import PenLine from 'lucide/dist/esm/icons/pen-line.mjs';
import Plus from 'lucide/dist/esm/icons/plus.mjs';
import Minus from 'lucide/dist/esm/icons/minus.mjs';
import Undo2 from 'lucide/dist/esm/icons/undo-2.mjs';
import Redo2 from 'lucide/dist/esm/icons/redo-2.mjs';
import Trash from 'lucide/dist/esm/icons/trash.mjs';
import Globe from 'lucide/dist/esm/icons/globe.mjs';
import Tablet from 'lucide/dist/esm/icons/tablet.mjs';
import MoveDiagonal2 from 'lucide/dist/esm/icons/move-diagonal-2.mjs';
import Inbox from 'lucide/dist/esm/icons/inbox.mjs';
import RectangleHorizontal from 'lucide/dist/esm/icons/rectangle-horizontal.mjs';
import RectangleVertical from 'lucide/dist/esm/icons/rectangle-vertical.mjs';
import Keyboard from 'lucide/dist/esm/icons/keyboard.mjs';
import Type from 'lucide/dist/esm/icons/type.mjs';
import Rocket from 'lucide/dist/esm/icons/rocket.mjs';
import Link from 'lucide/dist/esm/icons/link.mjs';
import Play from 'lucide/dist/esm/icons/play.mjs';
import Power from 'lucide/dist/esm/icons/power.mjs';
import FolderOpen from 'lucide/dist/esm/icons/folder-open.mjs';
import CornerUpLeft from 'lucide/dist/esm/icons/corner-up-left.mjs';
import LayoutGrid from 'lucide/dist/esm/icons/layout-grid.mjs';
import ImageIcon from 'lucide/dist/esm/icons/image.mjs';
import Search from 'lucide/dist/esm/icons/search.mjs';
import Ban from 'lucide/dist/esm/icons/ban.mjs';
import Palette from 'lucide/dist/esm/icons/palette.mjs';
import Sparkles from 'lucide/dist/esm/icons/sparkles.mjs';
import ListOrdered from 'lucide/dist/esm/icons/list-ordered.mjs';
import Upload from 'lucide/dist/esm/icons/upload.mjs';
import AppWindow from 'lucide/dist/esm/icons/app-window.mjs';
import SquareDashed from 'lucide/dist/esm/icons/square-dashed.mjs';
import MousePointerClick from 'lucide/dist/esm/icons/mouse-pointer-click.mjs';
import ChevronDown from 'lucide/dist/esm/icons/chevron-down.mjs';
import MicVocal from 'lucide/dist/esm/icons/mic-vocal.mjs';
import SlidersHorizontal from 'lucide/dist/esm/icons/sliders-horizontal.mjs';

export type IconNode = [string, Record<string, string | number>][];

export const ui = {
  Bot, House, Lock, X, ChevronRight, ChevronLeft, Terminal, ShieldAlert, Check, CircleAlert,
  TriangleAlert, Info, WifiOff, Clock, Music, AudioLines, Volume2, Gauge, Timer, Square,
  Volume1, VolumeX, Cpu, MemoryStick, Microchip, Thermometer, ArrowDownUp, ScanQrCode, Usb, Bluetooth, Monitor,
  Settings, ArrowLeftRight, LogOut, Pencil, PenLine, Plus, Minus, Undo2, Redo2, Trash, Globe, Tablet,
  MoveDiagonal2, Inbox, RectangleHorizontal, RectangleVertical, Keyboard, Type, Rocket, Link, Play, Power,
  FolderOpen, CornerUpLeft, LayoutGrid, ImageIcon, Search, Ban, Palette, Sparkles, ListOrdered, Upload,
  AppWindow, SquareDashed, MousePointerClick, ChevronDown, MicVocal, SlidersHorizontal,
} satisfies Record<string, IconNode>;

/** "arrow-left" / "arrow_left" / "ArrowLeft" → "ArrowLeft". */
export function pascal(name: string): string {
  return name
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((p) => p[0].toUpperCase() + p.slice(1))
    .join('');
}

/** "ArrowDown01" → "arrow-down-01" (its `pascal` is the export name again). */
export function kebab(name: string): string {
  return name
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/([A-Z])([A-Z][a-z])/g, '$1-$2')
    // A digit after a word starts a new part ("volume-2"), but not inside "2x2".
    .replace(/(?<=[a-zA-Z])(?<!\d[a-z])(\d)/g, '-$1')
    .toLowerCase();
}

let all: Promise<Record<string, unknown>> | null = null;
const full = () => (all ??= import('lucide') as unknown as Promise<Record<string, unknown>>);

/** Resolve a config icon name; `null` if Lucide has no such icon. */
export async function loadIcon(name: string): Promise<IconNode | null> {
  const mod = await full();
  const node = mod[pascal(name)];
  return Array.isArray(node) ? (node as IconNode) : null;
}

/** One Lucide icon for the picker: its config name, other names it answers to, its drawing. */
export interface IconEntry { name: string; aliases: string[]; node: IconNode }

let list: Promise<IconEntry[]> | null = null;

/**
 * Every Lucide icon (from the same lazily loaded chunk as `loadIcon`), sorted by name. Aliases
 * of one drawing are folded into one entry: the longest name is shown (`house` over `home`),
 * the others still match a search.
 */
export function loadIconList(): Promise<IconEntry[]> {
  list ??= full().then((mod) => {
    const byNode = new Map<unknown, string[]>();
    for (const [k, v] of Object.entries(mod)) {
      if (!Array.isArray(v)) continue; // `icons`, `createElement`, ...
      const names = byNode.get(v) ?? [];
      names.push(kebab(k));
      byNode.set(v, names);
    }
    const out: IconEntry[] = [];
    for (const [node, names] of byNode) {
      names.sort((a, b) => b.length - a.length || a.localeCompare(b));
      out.push({ name: names[0], aliases: names.slice(1), node: node as IconNode });
    }
    return out.sort((a, b) => a.name.localeCompare(b.name));
  });
  return list;
}

/** Icons matching `q` (name or alias), best first: exact, then prefix, then word prefix, then contains. */
export function searchIcons(icons: readonly IconEntry[], q: string, limit = 120): IconEntry[] {
  const s = q.trim().toLowerCase().replace(/[\s_]+/g, '-');
  if (!s) return icons.slice(0, limit);
  const score = (n: string) => (n === s ? 0 : n.startsWith(s) ? 1 : n.includes(`-${s}`) ? 2 : n.includes(s) ? 3 : 9);
  const hits: [number, IconEntry][] = [];
  for (const e of icons) {
    const best = Math.min(score(e.name), ...e.aliases.map(score));
    if (best < 9) hits.push([best, e]);
  }
  hits.sort((a, b) => a[0] - b[0] || a[1].name.length - b[1].name.length);
  return hits.slice(0, limit).map(([, e]) => e);
}

const esc = (v: string | number) => String(v).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

/** Inner SVG markup for an icon node. */
export function svgBody(node: IconNode): string {
  return node
    .map(([tag, attrs]) => `<${tag} ${Object.entries(attrs).map(([k, v]) => `${k}="${esc(v)}"`).join(' ')}/>`)
    .join('');
}
