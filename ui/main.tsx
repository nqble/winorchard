/**
 * Starts the window: loads the styles and puts the app inside TanStack Query's provider (see api/queries.ts).
 */
import { getCurrentWindow } from '@tauri-apps/api/window';
import { QueryClientProvider } from '@tanstack/react-query';
import { render } from 'preact';
import { queryClient, showCachedUpdates } from './api/queries';
import { App } from './App';
import { QueueProvider } from './queue/useQueue';
import { initDeveloperMode } from './settings/Developer';
import { readPreferences } from './settings/preferences';
import { disableBrowserFeatures } from './shell/noBrowser';
import { logWindowErrors } from './shell/windowErrors';
import { ToolRunsProvider } from './system/useToolRuns';
import './styles/app.css';

disableBrowserFeatures();
logWindowErrors();

/** Read when apps are added, so the setting counts from the next one on. */
const onePrompt = () => readPreferences().elevateBatches;

render(
  <QueryClientProvider client={queryClient}>
    <QueueProvider elevate={onePrompt}>
      <ToolRunsProvider>
        <App />
      </ToolRunsProvider>
    </QueueProvider>
  </QueryClientProvider>,
  document.getElementById('root')!,
);
// A hidden WebView can suspend animation frames. Yield once after synchronously mounting the shell.
setTimeout(() => {
  void getCurrentWindow().show();
  async function loadUpdates() {
    const preferences = readPreferences();
    await initDeveloperMode(preferences.developerMode).catch(() => undefined);
    await showCachedUpdates(preferences.checkOnLaunch);
  }
  void loadUpdates();
});
