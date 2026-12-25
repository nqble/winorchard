/** What the Left behind page says about each row, and in which group it is. Pure logic, used by `Leftovers.tsx`. */
import type { LeftBehind, Leftover } from '../bindings';
import { t } from '../i18n/language.ts';
import { isSameApp } from '../installed/installedList.ts';

const KB = 1024;

/** `unused`: opens nothing or holds nothing. `data`: something is in it, maybe the person's own. */
export function groupLeftovers(items: Leftover[]): Record<'unused' | 'data', Leftover[]> {
  const isUnused = (item: Leftover) => item.reason === 'empty' || item.reason === 'opensNothing';
  return { unused: items.filter(isUnused), data: items.filter((item) => !isUnused(item)) };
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
