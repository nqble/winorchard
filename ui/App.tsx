/**
 * The window's layout, matching the WinUI version: the title bar across the top; the tabs and the list of apps on
 * the left, straight on the Mica backdrop; the right pane on a slightly lighter layer with a rounded top-left corner
 * (WinUI's content layer). The right pane shows one app's details, or several selected apps to update together. The
 * queue of updates and installs lies over the bottom right corner (queue/QueueCard.tsx).
 */
import { setLanguage, t } from './i18n/language';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useMemo, useState } from 'preact/hooks';
import type { Package } from './api/client';
import { useInstalledIcons, useUpdates } from './api/queries';
import { commands } from './bindings';
import { DiscoverDetail, DiscoverList, useDiscover } from './discover/Discover';
import { InstalledDetail, InstalledList, useInstalled } from './installed/Installed';
import { useAppUpdate } from './settings/useAppUpdate';
import { Settings } from './settings/Settings';
import { QueueCard, QueueSpace } from './queue/QueueCard';
import { useQueue } from './queue/useQueue';
import { ReleaseNotes } from './releaseNotes/ReleaseNotes';
import { useReleaseNotes } from './releaseNotes/useReleaseNotes';
import {
  hasSavedPreferences,
  packageKey,
  readPreferences,
  savePreferences,
  visibleUpdate,
} from './settings/preferences';
import { QuitPrompt } from './shell/QuitPrompt';
import { TabStrip, type Tab } from './shell/TabStrip';
import { useBackground } from './shell/useBackground';
import { toggled } from './system/stepLook';
import { SystemDetail, SystemList, useSystem } from './system/System';
import { useToolRuns } from './system/useToolRuns';
import { TitleBar } from './shell/TitleBar';
import { clickSelection, EMPTY_SELECTION, keepListed, type Modifiers, type Selection } from './updates/selection';
import { SelectionView } from './updates/SelectionView';
import { UpdateDetail } from './updates/UpdateDetail';
import { UpdateList } from './updates/UpdateList';

/** The left pane's width, as in the WinUI version. */
const LIST_WIDTH = 360;

export function App() {
  const { queue, add, stop, clearFinished } = useQueue();
  // Topgrade and the queue both run installers, so each waits for the other to end.
  const toolRuns = useToolRuns();
  const acting = toolRuns.running;
  const busy = queue.running || acting;
  const appUpdate = useAppUpdate(busy);
  const startupUpdater = useState(() => readPreferences().checkAppUpdates)[0];
  const notes = useReleaseNotes(useState(hasSavedPreferences)[0]);
  const [tab, setTab] = useState<Tab>('updates');
  const installed = useInstalled(tab === 'installed');
  const discover = useDiscover();
  const updates = useUpdates();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [preferences, setPreferences] = useState(readPreferences);
  setLanguage(preferences.language);
  const system = useSystem(tab === 'system' && preferences.showSystemTab && !settingsOpen, preferences.toolsOff, (id) =>
    setPreferences((current) => ({ ...current, toolsOff: toggled(current.toolsOff, id) })),
  );
  const packages = useMemo(
    () => (updates.data ?? []).filter((pkg) => visibleUpdate(pkg, preferences)),
    [updates.data, preferences],
  );

  useEffect(() => {
    if (startupUpdater && appUpdate.enabled) void appUpdate.find();
  }, []);

  useEffect(() => {
    // The native window's theme decides Mica's color (and the page's prefers-color-scheme): follow Windows, or force
    // the chosen theme. Then match the page's tokens to it.
    void getCurrentWindow().setTheme(preferences.theme === 'system' ? null : preferences.theme);
    const windowsTheme = matchMedia('(prefers-color-scheme: light)');
    const apply = () => {
      document.documentElement.dataset.theme =
        preferences.theme === 'system' ? (windowsTheme.matches ? 'light' : 'dark') : preferences.theme;
    };
    apply();
    if (preferences.theme === 'system') windowsTheme.addEventListener('change', apply);
    return () => windowsTheme.removeEventListener('change', apply);
  }, [preferences.theme]);

  useEffect(() => {
    if (!preferences.showSystemTab && tab === 'system') setTab('updates');
  }, [preferences.showSystemTab, tab]);

  useEffect(() => {
    document.documentElement.lang = preferences.language;
    savePreferences(preferences);
  }, [preferences]);
  const icons = useInstalledIcons(packages).data;
  const [selection, setSelection] = useState<Selection>(EMPTY_SELECTION);
  const interrupted = useInterruptedUpdates(packages, setSelection);

  useEffect(() => {
    const resetSelections = () => {
      discover.setSelected(null);
      installed.setSelectedId(null);
      system.setSelected(null);
      system.setConfirm([]);
      setSelection(EMPTY_SELECTION);
      clearFinished();
      void commands.clearToolRuns();
    };
    window.addEventListener('winorchard:sample-mode', resetSelections);
    return () => window.removeEventListener('winorchard:sample-mode', resetSelections);
  }, [clearFinished]);

  // After a refresh, apps that were updated leave the list, and the selection.
  useEffect(
    () =>
      setSelection((current) =>
        keepListed(
          current,
          packages.map((p) => p.id),
        ),
      ),
    [packages],
  );

  const select = (pkg: Package, keys: Modifiers) => {
    setSelection((current) =>
      clickSelection(
        current,
        pkg.id,
        packages.map((p) => p.id),
        keys,
      ),
    );
  };

  const selected = packages.filter((p) => selection.ids.includes(p.id));
  const quitPrompt = useBackground(queue, toolRuns, appUpdate.active, preferences.language, () => {
    appUpdate.cancel();
    if (queue.running) stop();
    if (toolRuns.running) void commands.stopAfterTool();
  });
  // A question about quitting comes first; the notes return after it.
  const notesOpen = notes.open && !quitPrompt;

  return (
    <div class="flex h-full flex-col">
      <TitleBar
        appUpdate={appUpdate}
        settingsDisabled={notesOpen}
        onSettings={() => setSettingsOpen((open) => !open)}
      />
      {notesOpen && <ReleaseNotes notes={notes} language={preferences.language} />}
      <div class="flex min-h-0 grow flex-col" inert={notesOpen}>
        <p class="hidden px-4 py-1 text-xs text-caution [[data-sample-mode=true]_&]:block">
          {t('Sample data is on. Changes are simulated.')}
        </p>
        {quitPrompt && <QuitPrompt {...quitPrompt} />}
        {settingsOpen && (
          <Settings
            appUpdate={appUpdate}
            onShowNotes={notes.show}
            busy={busy}
            preferences={preferences}
            onChange={setPreferences}
            onClose={() => setSettingsOpen(false)}
          />
        )}
        <div
          class={settingsOpen ? 'hidden' : 'grid min-h-0 grow'}
          style={{ gridTemplateColumns: `${LIST_WIDTH}px 1fr` }}
        >
          <aside class="flex min-h-0 flex-col">
            <TabStrip current={tab} onChange={setTab} showSystem={preferences.showSystemTab} />
            {tab === 'system' && <SystemList state={system} busy={busy} />}
            {tab === 'installed' && <InstalledList state={installed} />}
            {tab === 'discover' && <DiscoverList state={discover} />}
            {tab === 'updates' ? (
              <UpdateList
                packages={packages}
                icons={icons}
                selectedIds={selection.ids}
                onClick={select}
                onUpdateAll={(all) => add(all, 'update')}
                busy={acting}
              />
            ) : null}
          </aside>
          <main class="flex min-h-0 flex-col overflow-y-auto rounded-tl-card border-t border-l border-line bg-layer">
            {tab === 'system' && <SystemDetail state={system} busy={busy} />}
            {tab === 'installed' && <InstalledDetail state={installed} busy={acting} />}
            {tab === 'discover' && <DiscoverDetail state={discover} busy={acting} />}
            {tab === 'updates' &&
              (selected.length > 1 ? (
                <SelectionView selected={selected} icons={icons} interrupted={interrupted} busy={acting} />
              ) : (
                <UpdateDetail
                  pkg={selected[0] ?? null}
                  icon={icons?.[selected[0]?.id.toLowerCase()]}
                  busy={acting}
                  onSkip={(pkg) => {
                    if (pkg.available)
                      setPreferences((current) => ({
                        ...current,
                        skipped: { ...current.skipped, [packageKey(pkg)]: pkg.available! },
                      }));
                  }}
                  onSelfUpdating={(pkg) =>
                    setPreferences((current) => ({
                      ...current,
                      selfUpdating: [...current.selfUpdating, packageKey(pkg)],
                    }))
                  }
                />
              ))}
            <QueueSpace />
          </main>
        </div>
        <QueueCard />
      </div>
    </div>
  );
}

/**
 * Once the first list of updates arrives, selects the apps a cut-off queue didn't get to (if they still need
 * updating) and returns true, so the selection's page can say what happened.
 */
function useInterruptedUpdates(packages: Package[], setSelection: (s: Selection) => void): boolean {
  const [checked, setChecked] = useState(false);
  const [interrupted, setInterrupted] = useState(false);
  useEffect(() => {
    if (checked || packages.length === 0) return;
    setChecked(true);
    commands.interruptedUpdates().then((left) => {
      const ids = left.map((app) => app.id).filter((id) => packages.some((p) => p.id === id));
      if (ids.length < 2) return;
      setSelection({ ids, anchor: null });
      setInterrupted(true);
    });
  }, [packages, checked]);
  return interrupted;
}
