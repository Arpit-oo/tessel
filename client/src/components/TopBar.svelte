<!-- Minimal top bar: Home (tap = deck root, long-press = toggle profile lock), location, agents, customise, edit, settings. -->
<script lang="ts">
  import { ui } from '../lib/icons';
  import { pressable } from '../lib/press';
  import { buzz } from '../lib/haptics';
  import type { ConnStatus } from '../lib/ws';
  import Icon from './Icon.svelte';

  let { profileName, path, locked, screen, badge, status, onhome, onlock, onagents, oncustomise, onedit, onsettings, oncrumb }: {
    profileName: string;
    path: string[];
    locked: boolean;
    screen: 'deck' | 'agents';
    badge: number;
    status: ConnStatus;
    onhome: () => void;
    onlock: () => void;
    onagents: () => void;
    /** Open the Customise sheet (theme, wallpaper, performance). */
    oncustomise: () => void;
    /** Enter edit mode (the only way in). */
    onedit: () => void;
    onsettings: () => void;
    /** Go back to crumb `depth` (0 = profile root). */
    oncrumb: (depth: number) => void;
  } = $props();

  let homeActive = $state(false);
  let agentsActive = $state(false);
</script>

<header class="bar">
  <button
    class="home"
    class:active={homeActive}
    class:locked
    aria-label={locked ? 'Home (profile locked; long-press to unlock)' : 'Home (long-press to lock profile)'}
    use:pressable={{
      has: { tap: true, long: true },
      onpress: (k) => { buzz('press'); if (k === 'long') onlock(); else onhome(); },
      onactive: (a) => (homeActive = a),
    }}
  >
    <Icon node={locked ? ui.Lock : ui.House} size={20} />
  </button>

  <nav class="where" aria-label="Location">
    {#if screen === 'agents'}
      <span class="crumb current">Agents</span>
    {:else}
      <button class="crumb" class:current={path.length === 0} onclick={() => oncrumb(0)}>
        {profileName || 'Tessel'}
      </button>
      {#each path as id, i (i)}
        <span class="sep"><Icon node={ui.ChevronRight} size={14} /></span>
        <button class="crumb" class:current={i === path.length - 1} onclick={() => oncrumb(i + 1)}>{id}</button>
      {/each}
    {/if}
    {#if locked}<span class="pin">Locked</span>{/if}
  </nav>

  {#if status !== 'open'}
    <div class="conn" role="status">
      <span class="dot"></span>{status === 'connecting' ? 'Connecting' : 'Reconnecting'}
    </div>
  {/if}

  <button
    class="agents"
    class:active={agentsActive}
    class:on={screen === 'agents'}
    class:alert={badge > 0}
    aria-label={badge > 0 ? `Agents, ${badge} waiting` : 'Agents'}
    use:pressable={{ has: { tap: true }, onpress: () => { buzz('press'); onagents(); }, onactive: (a) => (agentsActive = a) }}
  >
    <Icon node={ui.Bot} size={20} />
    {#if badge > 0}<span class="badge">{badge > 9 ? '9+' : badge}</span>{/if}
  </button>

  <button class="gear" aria-label="Customise" onclick={() => { buzz('press'); oncustomise(); }}>
    <Icon node={ui.Palette} size={20} />
  </button>

  {#if screen === 'deck'}
    <button class="gear" aria-label="Edit this page" onclick={() => { buzz('press'); onedit(); }}>
      <Icon node={ui.Pencil} size={19} />
    </button>
  {/if}

  <button class="gear" aria-label="Settings" onclick={() => { buzz('press'); onsettings(); }}>
    <Icon node={ui.Settings} size={20} />
  </button>
</header>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 52px;
    flex: none;
  }
  .home,
  .agents,
  .gear {
    position: relative;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    color: var(--muted);
    /* Chrome floats over the wallpaper: a small glass chip (cheap: three 44 px squares). */
    background: var(--chrome-bg);
    -webkit-backdrop-filter: blur(12px) saturate(1.3);
    backdrop-filter: blur(12px) saturate(1.3);
    border: 1px solid var(--line);
    box-shadow: inset 0 1px 0 var(--sheen);
    transition: transform 280ms var(--ease-out);
  }
  .gear:active { transform: scale(0.92); transition-duration: 100ms; color: var(--text); }
  .home.active,
  .agents.active { transform: scale(0.92); transition-duration: 100ms; color: var(--text); }
  .home.locked {
    color: var(--accent-ink);
    border-color: color-mix(in oklab, var(--accent) 45%, transparent);
    background: color-mix(in oklab, var(--accent) 12%, transparent);
  }
  .agents.on { color: var(--text); background: var(--surface-2); border-color: var(--line-2); }
  .agents.alert { color: var(--accent-ink); }
  .agents.alert::before {
    content: '';
    position: absolute;
    inset: -1px;
    border-radius: inherit;
    box-shadow: 0 0 0 1px var(--accent), 0 0 22px var(--accent-glow);
    animation: pulse 1.6s ease-in-out infinite;
  }
  .badge {
    position: absolute;
    top: -5px;
    right: -5px;
    min-width: 19px;
    height: 19px;
    padding: 0 5px;
    border-radius: 99px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 11px;
    font-weight: 800;
    line-height: 19px;
    text-align: center;
    box-shadow: 0 0 0 2px var(--bg), 0 0 12px var(--accent-glow);
    font-variant-numeric: tabular-nums;
  }

  .where {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 2px;
    overflow: hidden;
    white-space: nowrap;
  }
  .crumb {
    padding: 6px 6px;
    border-radius: 8px;
    font-size: 15px;
    font-weight: 600;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .crumb.current { color: var(--text); font-weight: 700; letter-spacing: -0.01em; }
  .sep { color: var(--faint); opacity: 0.6; }
  .pin {
    margin-left: 6px;
    padding: 3px 8px;
    border-radius: 99px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--accent-ink);
    background: var(--accent-soft);
  }

  .conn {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 11px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 600;
    color: var(--warn);
    background: color-mix(in oklab, var(--warn) 10%, transparent);
    border: 1px solid color-mix(in oklab, var(--warn) 25%, transparent);
    animation: fade-in 300ms var(--ease-out) backwards;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--warn);
    animation: blink 1.1s ease-in-out infinite;
  }

  @keyframes pulse { 50% { opacity: 0.25; } }
  @keyframes blink { 50% { opacity: 0.2; } }
  @keyframes fade-in { from { opacity: 0; transform: translateY(-4px); } }
</style>
