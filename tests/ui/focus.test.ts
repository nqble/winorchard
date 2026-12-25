/** Where the keyboard's focus goes, and that its ring can be seen. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { catchFocus } from '../../ui/components/focus.ts';

const STYLES = readFileSync(new URL('../../ui/styles/app.css', import.meta.url), 'utf8');

/** Runs `catchFocus` in a page where `active` has the focus; true if the focus moved. */
function moves(active: 'nothing' | 'a button'): boolean {
  const body = {};
  let moved = false;
  const page = { body, activeElement: active === 'nothing' ? body : {} };
  Object.defineProperty(globalThis, 'document', { value: page, configurable: true });
  catchFocus({ focus: () => (moved = true) } as unknown as HTMLElement);
  return moved;
}

test('lost focus is caught, but never taken from something else', () => {
  assert.equal(moves('nothing'), true);
  assert.equal(moves('a button'), false);
});

test('the focus ring is in the base layer, so a component can move it inside its edges', () => {
  // Outside any layer it beats every Tailwind class: `-outline-offset-2` did nothing, and lists cut the ring off.
  const base = STYLES.match(/@layer base \{[\s\S]*?\n\}/)?.[0] ?? '';
  assert.match(base, /:focus-visible \{/);
  assert.doesNotMatch(STYLES.replace(base, ''), /:focus-visible/);
});
