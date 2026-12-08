<!-- Claude Code sessions and permission cards. Deny = tap; Allow = tap, or a 600 ms hold when needs_hold. -->
<script lang="ts">
  import HoldRing from '../components/HoldRing.svelte';
  import Icon from '../components/Icon.svelte';
  import { allowButton } from '../lib/agents';
  import { buzz } from '../lib/haptics';
  import { ui } from '../lib/icons';
  import { pressable } from '../lib/press';
  import type { AgentSession, ClientMsg, Pending } from '../lib/protocol';
  import { formatElapsed, hostNow, PERMISSION_TIMEOUT_MS } from '../lib/time';

  const ALLOW_HOLD_MS = 600;

  let { sessions, pending, offset, send, onclose }: {
    sessions: AgentSession[];
    pending: Pending[];
    /** Host clock − local clock (ms). */
    offset: number;
    send: (m: ClientMsg) => void;
    onclose: () => void;
  } = $props();

  let now = $state(hostNow(0));
  $effect(() => {
    const tick = () => (now = hostNow(offset));
    tick();
    const id = setInterval(tick, 200);
    return () => clearInterval(id);
  });

  /** Decisions sent but not yet confirmed by the host's next Agents message. */
  let sent = $state<Record<string, 'allow' | 'deny'>>({});
  let pressing = $state<Record<string, boolean>>({});
  let closeActive = $state(false);

  // Forget decisions for cards the host no longer lists.
  $effect(() => {
    const live = new Set(pending.map((p) => p.req_id));
    for (const id of Object.keys(sent)) if (!live.has(id)) delete sent[id];
  });

  const waiting = $derived(pending.filter((p) => p.state === 'pending').length);

  function decide(p: Pending, allow: boolean) {
    // A hold that started just before expiry may finish after it: send nothing, show nothing.
    if (sent[p.req_id] || p.state !== 'pending' || p.expires_at_ms <= hostNow(offset)) return;
    sent[p.req_id] = allow ? 'allow' : 'deny';
    buzz('press');
    send({ t: 'agent_decision', req_id: p.req_id, allow });
  }

  function remaining(p: Pending): number {
    return Math.max(0, p.expires_at_ms - now);
  }

  const STATE_LABEL: Record<AgentSession['state'], string> = {
    thinking: 'Thinking',
    tool: 'Running',
    waiting: 'Waiting for you',
    idle: 'Idle',
    done: 'Done',
  };
</script>

<section class="agents">
  <header class="head">
    <div>
      <h1>Agents</h1>
      <p class="sub">
        {#if waiting > 0}<span class="hot">{waiting} waiting</span> · {/if}{sessions.length}
        {sessions.length === 1 ? 'session' : 'sessions'}
      </p>
    </div>
    <button
      class="close"
      class:active={closeActive}
      aria-label="Back to deck"
      use:pressable={{ has: { tap: true }, onpress: onclose, onactive: (a) => (closeActive = a) }}
    >
      <Icon node={ui.X} size={20} />
    </button>
  </header>

  <div class="cols">
    <div class="col">
      <h2>Permission requests</h2>
      {#each pending as p (p.req_id)}
        {@const left = remaining(p)}
        {@const timedOut = p.state === 'timed_out'}
        {@const decided = sent[p.req_id]}
        {@const allow = allowButton(p, decided)}
        <article class="card" class:timed-out={timedOut} class:urgent={!timedOut && left < 6000}>
          <div class="card-top">
            <div class="timer" aria-label="{Math.ceil(left / 1000)} seconds left">
              {#if timedOut}
                <Icon node={ui.Terminal} size={20} />
              {:else}
                <svg viewBox="0 0 40 40" class="countdown" aria-hidden="true">
                  <circle cx="20" cy="20" r="17" class="cd-track" />
                  <circle
                    cx="20"
                    cy="20"
                    r="17"
                    class="cd-fill"
                    pathLength="100"
                    stroke-dashoffset={100 - (100 * left) / PERMISSION_TIMEOUT_MS}
                  />
                </svg>
                <span class="secs">{Math.ceil(left / 1000)}</span>
              {/if}
            </div>
            <div class="meta">
              <div class="proj">{p.project}</div>
              <div class="tool-line">
                <span class="tool">{p.tool}</span>
                {#if timedOut}<span class="answered">Answered in terminal</span>{/if}
              </div>
            </div>
          </div>
          <pre class="summary mono" tabindex="0">{p.summary}{#if p.truncated}
… (cut off, see terminal){/if}</pre>
          {#if !timedOut}
            <div class="actions">
              <button
                class="btn deny"
                class:active={pressing[p.req_id + ':deny']}
                disabled={!!decided || left === 0}
                use:pressable={{
                  has: { tap: true },
                  disabled: !!decided || left === 0,
                  onpress: () => decide(p, false),
                  onactive: (a) => (pressing[p.req_id + ':deny'] = a),
                }}
              >
                {decided === 'deny' ? 'Denied' : 'Deny'}
              </button>
              <button
                class="btn allow"
                class:hold={p.needs_hold && !allow.blocked}
                class:blocked={allow.blocked}
                class:active={pressing[p.req_id + ':allow']}
                style:--hold-ms="{ALLOW_HOLD_MS}ms"
                disabled={!!decided || left === 0 || allow.blocked}
                use:pressable={{
                  has: p.needs_hold ? { hold: true } : { tap: true },
                  holdMs: ALLOW_HOLD_MS,
                  disabled: !!decided || left === 0 || allow.blocked,
                  onpress: () => decide(p, true),
                  onactive: (a) => (pressing[p.req_id + ':allow'] = a),
                }}
              >
                {#if p.needs_hold && !allow.blocked}
                  <span class="fill" aria-hidden="true"></span>
                  <span class="ring"><HoldRing active={!!pressing[p.req_id + ':allow']} ms={ALLOW_HOLD_MS} size={22} stroke={4} /></span>
                {/if}
                <span class="btn-label">{allow.label}</span>
              </button>
            </div>
          {/if}
        </article>
      {:else}
        <div class="calm">
          <Icon node={ui.Check} size={22} />
          <div>
            <div class="calm-title">All clear</div>
            <div class="calm-sub">When Claude Code asks for permission, the card shows up here.</div>
          </div>
        </div>
      {/each}
    </div>

    <div class="col">
      <h2>Sessions</h2>
      {#each sessions as s (s.id)}
        <div class="session state-{s.state}">
          <span class="dot" aria-hidden="true"></span>
          <div class="s-main">
            <div class="s-proj">{s.project}</div>
            <div class="s-state">
              {STATE_LABEL[s.state]}{#if s.state === 'tool' && s.tool}&nbsp;<b>{s.tool}</b>{/if}
              {#if s.last_tool && s.state !== 'tool'}<span class="s-last">· last {s.last_tool}</span>{/if}
            </div>
          </div>
          <div class="s-time">{formatElapsed(now - s.started_ms)}</div>
        </div>
      {:else}
        <div class="calm">
          <Icon node={ui.Terminal} size={22} />
          <div>
            <div class="calm-title">No sessions</div>
            <div class="calm-sub">Run <span class="mono">tessel install-hooks</span> on your PC, then start Claude Code.</div>
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

<style>
  .agents {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    animation: screen-in 340ms var(--ease-out) backwards;
  }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; padding: 4px 2px 0; }
  h1 { margin: 0; font-size: 28px; font-weight: 800; letter-spacing: -0.03em; }
  .sub { margin: 2px 0 0; color: var(--muted); font-size: 13.5px; font-weight: 500; }
  .hot { color: var(--accent-ink); font-weight: 700; }
  .close {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--muted);
    transition: transform 280ms var(--ease-out);
  }
  .close.active { transform: scale(0.92); transition-duration: 100ms; }

  .cols {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    touch-action: pan-y;
    display: grid;
    align-content: start;
    gap: 22px;
    padding-bottom: 12px;
    scrollbar-width: none;
  }
  @media (min-width: 860px) {
    .cols { grid-template-columns: minmax(0, 1.45fr) minmax(0, 1fr); align-items: start; }
  }
  .col { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  h2 {
    margin: 0 2px 2px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--faint);
  }

  /* Permission card */
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: calc(var(--radius) + 2px);
    background:
      linear-gradient(180deg, color-mix(in oklab, var(--accent) 9%, transparent), transparent 55%),
      var(--card);
    border: 1px solid color-mix(in oklab, var(--accent) 32%, var(--line));
    box-shadow: 0 18px 40px -18px color-mix(in oklab, var(--accent) 45%, var(--shadow-deep)), inset 0 1px 0 var(--sheen);
    animation: card-in 420ms var(--ease-out) backwards;
  }
  .card.urgent { border-color: color-mix(in oklab, var(--warn) 55%, transparent); }
  .card.timed-out {
    background: var(--card-2);
    border-color: var(--line);
    box-shadow: none;
    opacity: 0.55;
    filter: grayscale(1);
  }
  .card-top { display: flex; gap: 14px; align-items: center; }
  .timer {
    position: relative;
    width: 48px;
    height: 48px;
    flex: none;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .countdown { position: absolute; inset: 0; transform: rotate(-90deg); }
  .countdown circle { fill: none; stroke-width: 3.5; }
  .cd-track { stroke: var(--track); }
  .cd-fill {
    stroke: var(--accent);
    stroke-linecap: round;
    stroke-dasharray: 100;
    filter: drop-shadow(0 0 3px var(--accent-glow));
  }
  .urgent .cd-fill { stroke: var(--warn); }
  .secs { font-size: 15px; font-weight: 800; color: var(--text); font-variant-numeric: tabular-nums; }
  .meta { min-width: 0; }
  .proj { font-size: 17px; font-weight: 700; letter-spacing: -0.015em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tool-line { display: flex; align-items: center; gap: 8px; margin-top: 4px; flex-wrap: wrap; }
  .tool {
    padding: 2px 9px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 700;
    color: var(--accent-ink);
    background: var(--accent-soft);
  }
  .answered { font-size: 12.5px; font-weight: 600; color: var(--muted); }
  .summary {
    margin: 0;
    padding: 11px 13px;
    max-height: 40vh;
    touch-action: pan-y;
    overflow: auto;
    border-radius: 12px;
    background: var(--well);
    border: 1px solid var(--line);
    color: color-mix(in oklab, var(--text) 90%, transparent);
    font-size: 12.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
    -webkit-user-select: text;
    user-select: text;
  }

  .actions { display: grid; grid-template-columns: 1fr 1.6fr; gap: 10px; }
  .btn {
    position: relative;
    height: 54px;
    border-radius: 15px;
    font-size: 15.5px;
    font-weight: 700;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    transition: transform 260ms var(--ease-out);
  }
  .btn.active { transform: scale(0.965); transition-duration: 100ms; }
  .btn:disabled { opacity: 0.5; }
  .allow.blocked { background: var(--surface-2); border: 1px solid var(--line); box-shadow: none; color: var(--muted); font-size: 13.5px; }
  .deny {
    color: var(--danger-ink);
    background: color-mix(in oklab, var(--danger) 14%, transparent);
    border: 1px solid color-mix(in oklab, var(--danger) 35%, transparent);
  }
  .allow {
    color: var(--on-accent);
    background: linear-gradient(180deg, color-mix(in oklab, var(--accent) 100%, white 12%), var(--accent));
    box-shadow: 0 8px 24px -8px var(--accent-glow), inset 0 1px 0 rgb(255 255 255 / 0.25);
  }
  .allow.hold {
    color: var(--text);
    background: color-mix(in oklab, var(--accent) 22%, var(--card));
    border: 1px solid color-mix(in oklab, var(--accent) 55%, transparent);
    box-shadow: none;
  }
  /* Hold progress: a full-width accent layer scaled in from the left (transform only). */
  .fill {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, var(--accent), color-mix(in oklab, var(--accent) 80%, white 20%));
    transform-origin: left center;
    transform: scaleX(0);
    transition: transform 200ms var(--ease-out);
  }
  /* !important beats the reduced-motion override: the bar must track the real hold time. */
  .allow.hold.active .fill { transform: scaleX(1); transition: transform var(--hold-ms) linear !important; }
  /* While held, the accent fill runs under the label: switch to the on-accent ink. */
  .allow.hold.active { color: var(--on-accent); }
  .ring, .btn-label { position: relative; }
  .ring :global(.fill) { stroke: var(--on-accent); }

  /* Sessions */
  .session {
    --tone: var(--faint);
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 13px 14px;
    border-radius: 15px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .state-thinking { --tone: var(--accent); }
  .state-tool { --tone: var(--info); }
  .state-waiting { --tone: var(--warn); }
  .state-done { --tone: var(--ok); }
  .dot {
    width: 9px;
    height: 9px;
    flex: none;
    border-radius: 50%;
    background: var(--tone);
    box-shadow: 0 0 10px var(--tone);
  }
  .state-thinking .dot,
  .state-waiting .dot,
  .state-tool .dot { animation: breathe 1.4s ease-in-out infinite; }
  .s-main { flex: 1; min-width: 0; }
  .s-proj { font-weight: 700; font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .s-state { font-size: 12.5px; color: var(--muted); margin-top: 2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .s-state b { color: var(--text); font-weight: 700; }
  .state-waiting .s-state { color: var(--warn); }
  .s-last { color: var(--faint); }
  .s-time { font-size: 12.5px; color: var(--faint); font-variant-numeric: tabular-nums; font-weight: 600; }

  .calm {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 16px;
    border-radius: 16px;
    border: 1px dashed var(--line-2);
    color: var(--faint);
  }
  .calm-title { color: var(--text); font-weight: 700; font-size: 14.5px; }
  .calm-sub { font-size: 13px; color: var(--muted); margin-top: 2px; line-height: 1.45; }

  @keyframes screen-in { from { opacity: 0; transform: translateY(12px); } }
  @keyframes card-in { from { opacity: 0; transform: translateY(-10px) scale(0.97); } }
  @keyframes breathe { 50% { opacity: 0.35; transform: scale(0.8); } }
</style>
