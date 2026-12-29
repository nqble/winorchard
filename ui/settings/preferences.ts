/** Persisted preferences and the update-list policy. */
import type { Package } from '../api/client';
import type { Shortcuts } from '../bindings';
import { systemLanguage, type Language } from '../i18n/language.ts';

export type Preferences = {
  language: Language;
  theme: 'system' | 'dark' | 'light';
  checkOnLaunch: boolean;
  elevateBatches: boolean;
  showUnknownVersions: boolean;
  /** The Tools tab, which was named System until 1.1.0. */
  showSystemTab: boolean;
  checkAppUpdates: boolean;
  /** What apps installed here may add (`desktopShortcuts` counts for updates too); the suggestion when `askShortcuts` is on. */
  desktopShortcuts: boolean;
  startMenuEntries: boolean;
  askShortcuts: boolean;
  /** Shows the Developer section in Settings. */
  developerMode: boolean;
  skipped: Record<string, string>;
  selfUpdating: string[];
  /** Topgrade's ids of tools "Update all" leaves out, and of those it includes though they start left out (tools/tools.ts). */
  toolsOff: string[];
  toolsOn: string[];
};

const STORAGE_KEY = 'winorchard.preferences.v1';
export const DEFAULT_PREFERENCES: Preferences = {
  get language() {
    return systemLanguage();
  },
  theme: 'system',
  checkOnLaunch: true,
  elevateBatches: true,
  showUnknownVersions: true,
  showSystemTab: true,
  checkAppUpdates: true,
  desktopShortcuts: true,
  startMenuEntries: true,
  askShortcuts: false,
  developerMode: false,
  skipped: {},
  selfUpdating: [],
  toolsOff: [],
  toolsOn: [],
};

export function packageKey(pkg: Pick<Package, 'source' | 'id'>): string {
  return JSON.stringify([pkg.source, pkg.id]);
}

export function visibleUpdate(pkg: Package, preferences: Preferences): boolean {
  const key = packageKey(pkg);
  if (!preferences.showUnknownVersions && pkg.version.toLowerCase() === 'unknown') return false;
  return !preferences.selfUpdating.includes(key) && preferences.skipped[key] !== pkg.available;
}

/** False on the very first start. */
export function hasSavedPreferences(): boolean {
  return localStorage.getItem(STORAGE_KEY) !== null;
}

/** WinOrchard 1.1.0 and older saved "zh-CN" for Simplified Chinese; keep those choices after the upgrade. */
function storedLanguage(value: unknown): Language {
  if (value === 'en' || value === 'zh-Hans' || value === 'zh-Hant') return value;
  if (value === 'zh-CN') return 'zh-Hans';
  if (value === 'zh-TW') return 'zh-Hant';
  return systemLanguage();
}

export function readPreferences(): Preferences {
  try {
    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}');
    return {
      language: storedLanguage(stored.language),
      theme: stored.theme === 'light' || stored.theme === 'dark' ? stored.theme : 'system',
      checkOnLaunch: stored.checkOnLaunch !== false,
      elevateBatches: stored.elevateBatches !== false,
      showUnknownVersions: stored.showUnknownVersions !== false,
      showSystemTab: stored.showSystemTab !== false,
      checkAppUpdates: stored.checkAppUpdates !== false,
      desktopShortcuts: stored.desktopShortcuts !== false,
      startMenuEntries: stored.startMenuEntries !== false,
      askShortcuts: stored.askShortcuts === true,
      developerMode: stored.developerMode === true,
      skipped: stored.skipped && typeof stored.skipped === 'object' ? stored.skipped : {},
      selfUpdating: Array.isArray(stored.selfUpdating) ? stored.selfUpdating : [],
      toolsOff: Array.isArray(stored.toolsOff) ? stored.toolsOff : [],
      toolsOn: Array.isArray(stored.toolsOn) ? stored.toolsOn : [],
    };
  } catch {
    return DEFAULT_PREFERENCES;
  }
}

export function savedShortcuts(): Shortcuts {
  const { desktopShortcuts, startMenuEntries } = readPreferences();
  return { desktop: desktopShortcuts, startMenu: startMenuEntries };
}

export function savePreferences(preferences: Preferences): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(preferences));
}
