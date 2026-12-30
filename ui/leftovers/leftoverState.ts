/** What the Left behind page says about each row, and in which group it is. Pure logic, used by `Leftovers.tsx`. */
import type { LeftBehind, Leftover, Problem } from '../bindings';
import { t } from '../i18n/language.ts';
import { isSameApp } from '../installed/installedList.ts';

const KB = 1024;

/** `unused`: opens nothing or holds nothing. `data`: something is in it, maybe the person's own. */
export function groupLeftovers(items: Leftover[]): Record<'unused' | 'data', Leftover[]> {
  const isUnused = (item: Leftover) => item.reason === 'empty' || item.reason === 'opensNothing';
  return { unused: items.filter(isUnused), data: items.filter((item) => !isUnused(item)) };
}

/** The app's own folder with files in it may hold the person's own: Rust refuses to remove it, so it has no box. */
export function canRemove(item: Leftover): boolean {
  return item.reason !== 'installedHere';
}

/** Only what nothing uses any more. Settings and data wait for the person to choose them. */
export function tickedAtFirst(items: Leftover[]): number[] {
  return groupLeftovers(items).unused.map((item) => item.number);
}

/** For the row in the list of apps, and Remove's button. */
export function countItems(count: number): string {
  return count === 1 ? t('1 item') : t('{0} items', count);
}

export function removedCount(count: number): string {
  return count === 1 ? t('1 item removed') : t('{0} items removed', count);
}

/** What a removal came to: "2 items removed. Files are in the Recycle Bin." Empty when nothing was removed. */
export function removedText(removed: Leftover[]): string {
  if (removed.length === 0) return '';
  const count = removedCount(removed.length);
  const isInBin = (item: Leftover) => isInExplorer(item) && item.problem !== 'notInBin';
  return removed.some(isInBin) ? t('{0}. Files are in the Recycle Bin.', count) : count;
}

/** How many rows a removal or Undo couldn't do. */
export function failedText({ items, removed }: LeftBehind): string {
  const failed = (list: Leftover[]) => list.filter((item) => item.problem).length;
  const [stayed, notBack] = [failed(items), failed(removed)];
  if (notBack > 0)
    return notBack === 1 ? t("1 item couldn't be put back.") : t("{0} items couldn't be put back.", notBack);
  if (stayed > 0) return stayed === 1 ? t("1 item couldn't be removed.") : t("{0} items couldn't be removed.", stayed);
  return '';
}

export function problemText(problem: Problem): string {
  switch (problem) {
    case 'changed':
      return t('It has changed since, so it stays.');
    case 'inUse':
      return t('A program is using it. Close the program and try again.');
    case 'tooBig':
      return t('Too big for the Recycle Bin, so it stays.');
    case 'noWayBack':
      return t("Removing it couldn't be undone, so it stays.");
    case 'inTheWay':
      return t('Something else is there now.');
    case 'notInBin':
      return t('No longer in the Recycle Bin.');
    case 'refused':
      return t("Windows didn't allow it.");
  }
}

export function findList(lists: LeftBehind[], id: string): LeftBehind | null {
  return lists.find((list) => isSameApp(list.app.id, id)) ?? null;
}

/** Folders and shortcuts are files; File Explorer can't show the rest. */
export function isInExplorer(item: Leftover): boolean {
  return item.kind === 'folder' || item.kind === 'shortcut';
}

/** "Startup entry · Opens player.exe, which is gone". A folder needs no word for what it is. */
export function describeLeftover(item: Leftover): string {
  const size = item.bytes === null ? '' : sizeText(item.bytes);
  return [kindText(item), reasonText(item), size].filter(Boolean).join(' · ');
}

function kindText({ kind }: Leftover): string {
  switch (kind) {
    case 'folder':
      return '';
    case 'registryKey':
      return t('Registry key');
    case 'shortcut':
      return t('Shortcut');
    case 'startup':
      return t('Startup entry');
    case 'appPath':
      return t('App path');
    case 'task':
      return t('Scheduled task');
  }
}

function reasonText({ reason, program }: Leftover): string {
  switch (reason) {
    case 'empty':
      return t('Empty folder');
    case 'opensNothing':
      return t('Opens {0}, which is gone', program?.split('\\').pop() ?? '');
    case 'installedHere':
      return t('The app was installed here');
    case 'namedAfterApp':
      return t('Named after the app');
  }
}

/** Counted like File Explorer does: "12.4 KB", "830 MB". */
export function sizeText(bytes: number): string {
  const units = ['KB', 'MB', 'GB'];
  // "0.0 KB" would read as empty.
  let [size, unit] = [Math.max(bytes / KB, 0.1), 0];
  while (size >= KB && unit < units.length - 1) {
    size /= KB;
    unit += 1;
  }
  return `${size < 100 ? size.toFixed(1) : Math.round(size)} ${units[unit]}`;
}
