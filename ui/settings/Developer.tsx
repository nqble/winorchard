/** Settings > Developer, shown by "Developer mode": sample data, caches, the administrator prompt and the log. */
import { t } from '../i18n/language';
import { useIsFetching } from '@tanstack/react-query';
import { useEffect, useState } from 'preact/hooks';
import { queryClient, showCachedUpdates } from '../api/queries';
import { commands } from '../bindings';
import { Button } from '../components/Button';
import { Switch } from '../components/Switch';
import { forgetLastTools } from '../tools/lastTools';

type Options = { sample: boolean; failures: boolean };

const OFF: Options = { sample: false, failures: false };
const KEY = 'winorchard.developer.v1';

export function developerOptions(): Options {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? '{}');
    return { sample: saved.sample === true, failures: saved.failures === true };
  } catch {
    return OFF;
  }
}

export function reportSampleMode(active: boolean) {
  document.documentElement.dataset.sampleMode = String(active);
}

/** At startup: applies the saved options, or none of them while "Developer mode" is off. */
export async function initDeveloperMode(enabled: boolean) {
  const options = enabled ? developerOptions() : OFF;
  reportSampleMode(await commands.developerConfigure(options.sample, options.failures));
}

/** Applies and saves new options, and swaps every list between real and sample apps. Returns whether sample mode is on. */
async function applyOptions(next: Options): Promise<boolean> {
  const wasActive = document.documentElement.dataset.sampleMode === 'true';
  await queryClient.cancelQueries();
  const active = await commands.developerConfigure(next.sample, next.failures);
  localStorage.setItem(KEY, JSON.stringify(next));
  reportSampleMode(active);
  if (active !== wasActive) {
    queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== 'updates' });
    queryClient.setQueryData(['updates'], []);
    queryClient.getMutationCache().clear();
    window.dispatchEvent(new Event('winorchard:sample-mode'));
    await showCachedUpdates(true);
  }
  return active;
}

/** For when "Developer mode" is switched off: sample apps must not stay behind where nothing can turn them off. */
export async function turnOffDeveloperOptions() {
  await applyOptions(OFF);
}

const TEXT = {
  get title() {
    return t('Developer');
  },
  get description() {
    return t('Nothing here installs or updates your apps.');
  },
  get sample() {
    return t('Use sample data');
  },
  get sampleDescription() {
    return t('Changes to apps and tools are simulated.');
  },
  get failures() {
    return t('Make sample operations fail');
  },
  get clear() {
    return t('Clear all caches');
  },
  get cleared() {
    return t('Caches cleared.');
  },
  get reset() {
    return t('Reset settings');
  },
  get resetDone() {
    return t('Settings reset.');
  },
  get open() {
    return t('Open log file');
  },
  get refresh() {
    return t('Check for updates');
  },
  get admin() {
    return t('Test administrator prompt');
  },
  get log() {
    return t('Log');
  },
  get refreshLog() {
    return t('Refresh log');
  },
  get emptyLog() {
    return t('No log entries.');
  },
  get sampleLocked() {
    return t('Turned on by --sample for this session.');
  },
};

type Props = { busy: boolean; resetSettings: () => void };

export function Developer({ busy, resetSettings }: Props) {
  const [options, setOptions] = useState(developerOptions);
  const [forced, setForced] = useState(document.documentElement.dataset.sampleMode === 'true' && !options.sample);
  const [running, setRunning] = useState(false);
  const [message, setMessage] = useState('');
  const refreshInProgress = useIsFetching({ queryKey: ['updates'] }) > 0;
  const [log, setLog] = useState('');

  async function refreshLog() {
    const result = await commands.developerLog();
    setLog(result.status === 'ok' ? result.data : result.error);
  }

  useEffect(() => {
    void refreshLog();
  }, []);

  async function task(action: () => Promise<void>) {
    if (running) return;
    setRunning(true);
    setMessage('');
    try {
      await action();
      await refreshLog();
    } catch (error) {
      setMessage(String(error));
    } finally {
      setRunning(false);
    }
  }

  async function change(next: Options) {
    const active = await applyOptions(next);
    setOptions(next);
    setForced(active && !next.sample);
  }

  async function clear() {
    const result = await commands.developerClearCache();
    if (result.status === 'error') throw new Error(result.error);
    await queryClient.cancelQueries();
    forgetLastTools();
    queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== 'updates' });
    queryClient.setQueryData(['updates'], []);
    setMessage(TEXT.cleared);
  }

  const disabled = busy || running;
  return (
    <section class="space-y-1 pt-4" aria-label={TEXT.title}>
      <h2 class="font-semibold">{TEXT.title}</h2>
      <p class="pb-1 text-xs text-muted">{TEXT.description}</p>
      <div class="space-y-3 rounded-card border border-line bg-card p-4">
        <label class="flex items-center justify-between gap-4">
          <span>
            {TEXT.sample}
            <span class="block text-xs text-muted">{TEXT.sampleDescription}</span>
          </span>
          <Switch
            label={TEXT.sample}
            checked={options.sample || forced}
            disabled={disabled || forced}
            change={() => void task(() => change({ ...options, sample: !options.sample }))}
          />
        </label>
        {forced && <p class="text-xs text-caution">{TEXT.sampleLocked}</p>}
        <label class="flex items-center justify-between gap-4">
          {TEXT.failures}
          <Switch
            label={TEXT.failures}
            checked={options.failures}
            disabled={disabled}
            change={() => void task(() => change({ ...options, failures: !options.failures }))}
          />
        </label>
      </div>
      <div class="flex flex-wrap gap-2 rounded-card border border-line bg-card p-4">
        <Button disabled={disabled || refreshInProgress} onClick={() => task(clear)}>
          {TEXT.clear}
        </Button>
        <Button
          disabled={disabled}
          onClick={() =>
            task(async () => {
              await change(OFF);
              resetSettings();
              setMessage(TEXT.resetDone);
            })
          }
        >
          {TEXT.reset}
        </Button>
        <Button
          disabled={running}
          onClick={() =>
            task(async () => {
              const result = await commands.developerOpenLog();
              if (result.status === 'error') throw new Error(result.error);
            })
          }
        >
          {TEXT.open}
        </Button>
        <Button disabled={disabled} onClick={() => task(() => showCachedUpdates(true))}>
          {TEXT.refresh}
        </Button>
        <Button
          disabled={disabled || options.sample || forced}
          onClick={() =>
            task(async () => {
              const result = await commands.developerAdminPrompt();
              if (result.status === 'error') throw new Error(result.error);
              setMessage(result.data);
            })
          }
        >
          {TEXT.admin}
        </Button>
      </div>
      {message && (
        <p class="p-2 text-sm" role="status">
          {message}
        </p>
      )}
      <div class="rounded-card border border-line bg-card p-4">
        <header class="mb-2 flex items-center justify-between">
          <h3 class="font-semibold">{TEXT.log}</h3>
          <Button disabled={running} onClick={refreshLog}>
            {TEXT.refreshLog}
          </Button>
        </header>
        <pre tabIndex={0} class="max-h-64 overflow-auto text-xs select-text" aria-label={TEXT.log}>
          {log || TEXT.emptyLog}
        </pre>
      </div>
    </section>
  );
}
