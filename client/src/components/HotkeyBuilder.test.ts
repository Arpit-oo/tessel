import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { parse } from 'svelte/compiler';
import { render } from 'svelte/server';
import HotkeyBuilder from './HotkeyBuilder.svelte';

type Node = { type?: string; [k: string]: unknown };

/** Every `{#each}` block in the component's template. */
function eachBlocks(src: string): Node[] {
  const out: Node[] = [];
  const walk = (n: unknown) => {
    if (Array.isArray(n)) return n.forEach(walk);
    if (!n || typeof n !== 'object') return;
    const node = n as Node;
    if (node.type === 'EachBlock') out.push(node);
    for (const [k, v] of Object.entries(node)) if (k !== 'parent') walk(v);
  };
  walk(parse(src, { modern: true }).fragment);
  return out;
}

describe('HotkeyBuilder', () => {
  it('renders_duplicate_chips', () => {
    // A valid hand-written config can repeat a key (`ctrl+ctrl+b`).
    const { body } = render(HotkeyBuilder, { props: { value: 'ctrl+ctrl+b', onchange: () => {} } });
    expect(body.match(/<kbd/g)?.length).toBe(3);
  });

  it('chips_are_keyed_by_index_not_text', () => {
    // Keyed by chip text, a repeated key throws each_key_duplicate in the browser and the Actions
    // tab dies. The DOM-less test env can't mount it, so check the key expression itself.
    const src = readFileSync(new URL('./HotkeyBuilder.svelte', import.meta.url), 'utf8');
    const chips = eachBlocks(src).find((b) => (b.expression as Node).type === 'Identifier' && (b.expression as { name: string }).name === 'chips');
    expect(chips).toBeDefined();
    const key = chips!.key as { type: string; name?: string } | null;
    // Unkeyed or keyed by the index are both fine; keyed by the chip itself is not.
    if (key) expect(key).toMatchObject({ type: 'Identifier', name: chips!.index });
  });
});
