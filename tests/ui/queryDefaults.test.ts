/** Questions to Rust are answered on this PC, so they work without a connection. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { MutationObserver, onlineManager, QueryClient, QueryObserver } from '@tanstack/query-core';
import { KEEP_LAST_ANSWER, QUERY_DEFAULTS } from '../../ui/api/queryDefaults.ts';

const LONG_ENOUGH_MS = 500;

/** `null` when it doesn't answer: without a connection, a paused question waits for good. */
function answer<T>(asked: Promise<T>): Promise<T | null> {
  return Promise.race([asked, new Promise<null>((done) => setTimeout(done, LONG_ENOUGH_MS, null))]);
}

test('lists and actions work while Windows is offline', async () => {
  const client = new QueryClient({ defaultOptions: QUERY_DEFAULTS });
  onlineManager.setOnline(false);
  try {
    const list = client.fetchQuery({ queryKey: ['updates'], queryFn: async () => 'list' });
    assert.equal(await answer(list), 'list');
    const run = new MutationObserver(client, { mutationFn: async () => 'ran' });
    assert.equal(await answer(run.mutate()), 'ran');
  } finally {
    onlineManager.setOnline(true);
    client.clear();
  }
});

test('a list stays while the next one is read', async () => {
  const client = new QueryClient({ defaultOptions: QUERY_DEFAULTS });
  const list = (check: number) => ({
    queryKey: ['installed', check],
    queryFn: async () => `list ${check}`,
    ...KEEP_LAST_ANSWER,
  });
  const observer = new QueryObserver(client, list(1));
  const seen: unknown[] = [];
  const stop = observer.subscribe((result) => seen.push(result.data));
  await answer(client.fetchQuery(list(1)));
  observer.setOptions(list(2));
  assert.equal(observer.getCurrentResult().data, 'list 1');
  await answer(client.fetchQuery(list(2)));
  assert.equal(observer.getCurrentResult().data, 'list 2');
  assert.ok(!seen.slice(seen.indexOf('list 1')).includes(undefined));
  stop();
  client.clear();
});
