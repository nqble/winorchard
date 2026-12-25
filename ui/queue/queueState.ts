/**
 * What the queue (src-tauri/src/queue/) means for a screen: its title, what can still be done with it, and how one
 * app is doing. Pure logic, used by `QueueCard.tsx`, the app panes and `shell/useBackground.ts`.
 */
import type { Package, QueueItem, QueueView } from '../bindings';
import type { GlyphName } from '../components/Glyph';
import { t } from '../i18n/language.ts';
import { isTool } from '../tools/tools.ts';
import { ACTION_TEXTS } from './actionTexts.ts';

export const EMPTY_QUEUE: QueueView = {
  revision: 0,
  items: [],
  running: false,
  askingForAdmin: false,
  adminDeclined: false,
};

/** Answers can arrive out of order: an older picture of the queue never replaces a newer one. */
export function newer(current: QueueView, next: QueueView): QueueView {
  return next.revision >= current.revision ? next : current;
}

/** winget ids don't tell upper from lower case. */
export function findItem(queue: QueueView, pkg: Pick<Package, 'id' | 'source'>): QueueItem | undefined {
  const id = pkg.id.toLowerCase();
  return queue.items.find((item) => item.pkg.id.toLowerCase() === id && item.pkg.source === pkg.source);
}

/** Whether an app can be added: it isn't in the queue, or it failed there. */
export function canAdd(item: QueueItem | undefined): boolean {
  return !item || item.state === 'failed';
}

/** Apps with nothing left to update, updated or uninstalled, that were in the queue `before` and have left it. */
export function settledAndGone(before: QueueView, now: QueueView): Package[] {
  const settled = withState(before, 'done').filter((item) => item.action !== 'install');
  return settled.map((item) => item.pkg).filter((pkg) => !findItem(now, pkg));
}

export function isPending(item: QueueItem | undefined): boolean {
  return item?.state === 'waiting' || item?.state === 'running';
}

export function withState(queue: QueueView, state: QueueItem['state']): QueueItem[] {
  return queue.items.filter((item) => item.state === state);
}

/** How an app is doing, in a word or two, for the lists. */
export function stateText({ action, state }: Pick<QueueItem, 'action' | 'state'>): string {
  switch (state) {
    case 'waiting':
      return t('Waiting');
    case 'running':
      return ACTION_TEXTS[action].running();
    case 'done':
      return ACTION_TEXTS[action].doneRow();
    case 'restart':
      return t('Restart needed');
    case 'failed':
      return t('Failed');
  }
}

/** Apps the queue is through with, however they ended. */
export function finishedCount(queue: QueueView): number {
  return queue.items.filter((item) => !isPending(item)).length;
}

/** The open card's groups. The running app is in none of them: the title names it. */
export function groupItems(queue: QueueView): Record<'attention' | 'waiting' | 'done', QueueItem[]> {
  return {
    attention: [...withState(queue, 'failed'), ...withState(queue, 'restart')],
    waiting: withState(queue, 'waiting'),
    done: withState(queue, 'done'),
  };
}

/** True when the queue ended with nothing left to read, so its card can go by itself. */
export function endedWell(queue: QueueView): boolean {
  return !queue.running && queue.items.length > 0 && queue.items.every((item) => item.state === 'done');
}

/** True when it ended with a failure, or an app that needs a restart. */
export function queueNeedsAttention(queue: QueueView): boolean {
  return !queue.running && queue.items.length > 0 && !endedWell(queue);
}

type Summary = { title: string; subtitle: string; glyph?: GlyphName };

/** The card's two lines, also used for the notification area icon. */
export function describe(queue: QueueView): Summary {
  if (queue.askingForAdmin) {
    return { title: t('Waiting for permission…'), subtitle: t('Click Yes in the Windows prompt.') };
  }
  return queue.running ? describeRunning(queue) : describeFinished(queue);
}

function describeRunning(queue: QueueView): Summary {
  const total = queue.items.length;
  const running = withState(queue, 'running')[0];
  const subtitle = total > 1 ? t('{0} of {1} finished', finishedCount(queue), total) : '';
  if (!running) return { title: t('Getting ready…'), subtitle };
  const { action, pkg } = running;
  return { title: ACTION_TEXTS[action].runningTitle(pkg.name), subtitle };
}

function describeFinished(queue: QueueView): Summary {
  const failed = withState(queue, 'failed');
  const restarts = withState(queue, 'restart');
  const good = queue.items.filter((item) => item.state === 'done' || item.state === 'restart');
  if (failed.length > 0) {
    const title =
      good.length > 0
        ? t('{0} done · {1} failed', good.length, failed.length)
        : failed.length === 1
          ? t('{0} failed', failed[0].pkg.name)
          : t('{0} failed', failed.length);
    return { title, subtitle: '', glyph: 'caution' };
  }
  const subtitle = restarts.length > 0 ? t('Restart Windows to finish.') : '';
  return { title: doneTitle(good), subtitle, glyph: restarts.length > 0 ? 'restart' : 'check' };
}

function doneTitle(items: QueueItem[]): string {
  // "Ready" fits neither an app that is gone nor a tool.
  const plain = items.some((item) => item.action === 'uninstall' || isTool(item.pkg));
  if (items.length !== 1) return plain ? t('{0} done', items.length) : t('{0} apps are ready', items.length);
  const { action, pkg } = items[0];
  return ACTION_TEXTS[action].doneTitle(pkg.name);
}
