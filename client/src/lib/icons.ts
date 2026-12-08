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

export type IconNode = [string, Record<string, string | number>][];

export const ui = {
  Bot, House, Lock, X, ChevronRight, ChevronLeft, Terminal, ShieldAlert, Check, CircleAlert,
  TriangleAlert, Info, WifiOff, Clock, Music, AudioLines, Volume2, Gauge, Timer, Square,
  Volume1, VolumeX, Cpu, MemoryStick, Microchip, Thermometer, ArrowDownUp, ScanQrCode, Usb, Monitor,
  Settings, ArrowLeftRight, LogOut, Pencil, PenLine, Plus, Minus, Undo2, Redo2, Trash, Globe, Tablet,
  MoveDiagonal2, Inbox, RectangleHorizontal, RectangleVertical,
} satisfies Record<string, IconNode>;

/** "arrow-left" / "arrow_left" / "ArrowLeft" → "ArrowLeft". */
export function pascal(name: string): string {
  return name
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((p) => p[0].toUpperCase() + p.slice(1))
    .join('');
}

let all: Promise<Record<string, unknown>> | null = null;

/** Resolve a config icon name; `null` if Lucide has no such icon. */
export async function loadIcon(name: string): Promise<IconNode | null> {
  all ??= import('lucide') as unknown as Promise<Record<string, unknown>>;
  const mod = await all;
  const node = mod[pascal(name)];
  return Array.isArray(node) ? (node as IconNode) : null;
}

const esc = (v: string | number) => String(v).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

/** Inner SVG markup for an icon node. */
export function svgBody(node: IconNode): string {
  return node
    .map(([tag, attrs]) => `<${tag} ${Object.entries(attrs).map(([k, v]) => `${k}="${esc(v)}"`).join(' ')}/>`)
    .join('');
}
