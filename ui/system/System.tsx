/**
 * The System tab, WinUI-style: Topgrade's tools on the left, each with a switch (only ready ones start on, see
 * `stepLook.ts`), and one "Update N tools" button; on the right, what a selected tool runs, the confirmation and
 * the logs (`ToolLog.tsx`). The Topgrade work itself is in `src-tauri/src/topgrade/`.
 */
import { diagnosticText, t } from '../i18n/language';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useState } from 'preact/hooks';
import { api } from '../api/client';
import { useStepPreview, useTopgradeAvailable, useTopgradeSteps } from '../api/queries';
import { commands, type Package, type ToolRun, type TopgradeStep } from '../bindings';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { Switch } from '../components/Switch';
import { findItem, isPending } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import { isReady, stepIcon } from './stepLook';
import { ToolLog } from './ToolLog';
import { findRun, progressText, startedRuns, stateText } from './toolRuns';
import { useToolRuns } from './useToolRuns';

const TEXT = {
  get scan() {
    return t('Look for tools again');
  },
  get checking() {
    return t('Looking for tools…');
  },
  run: (count: number) => {
    if (count === 0) return t('Update tools');
    return count === 1 ? t('Update 1 tool') : t('Update {0} tools', count);
  },
  get runOne() {
    return t('Run this step');
  },
  get cancel() {
    return t('Cancel');
  },
  get stop() {
    return t('Stop after this step');
  },
  get stopping() {
    return t('Stopping after this step…');
  },
  get plan() {
    return t('System updates');
  },
  get empty() {
    return t('Switch on the tools to update. Select one to see what it runs.');
  },
  get notReady() {
    return t("WinOrchard can't run this tool now.");
  },
  get none() {
    return t('No tools found.');
  },
  get preview() {
    return t('What it runs');
  },
  get log() {
    return t('Log');
  },
  get preparing() {
    return t('Preparing preview…');
  },
  get setup() {
    return t('Update everything else with Topgrade');
  },
  get setupDescription() {
    return t('Tools such as Scoop, npm, pip, Rust and WSL.');
  },
  get install() {
    return t('Install Topgrade');
  },
  get installing() {
    return t('Installing Topgrade…');
  },
  get learn() {
    return t('Learn more');
  },
  get confirmation() {
    return t('Run the selected updates?');
  },
};

/** Installed through the queue; when that ends, `useQueue` looks for it again. */
const TOPGRADE: Package = {
  id: 'topgrade-rs.topgrade',
  name: 'Topgrade',
  source: 'winget',
  version: '',
  available: null,
};

/** `toolsOff` are the tools switched off here; they stay off after the window closed (`settings/preferences.ts`). */
export function useSystem(active: boolean, toolsOff: string[], toggle: (id: string) => void) {
  const availability = useTopgradeAvailable(active);
  const runs = useToolRuns();
  // Topgrade can't look for tools while it updates some.
  const steps = useTopgradeSteps(active && availability.data === true && !runs.running);
  const [selected, setSelected] = useState<TopgradeStep | null>(null);
  const [confirm, setConfirm] = useState<string[]>([]);
  const [startError, setStartError] = useState('');
  const preview = useStepPreview(
    active && !steps.isFetching && !runs.running && confirm.length === 0 ? selected?.id : undefined,
  );
  const { queue, add } = useQueue();
  const install = findItem(queue, TOPGRADE);

  const rows = steps.data ?? [];
  // Only ready steps can be included; the user switches them off one by one.
  const checked = rows.flatMap((step) =>
    step.id && isReady(step.status) && !toolsOff.includes(step.id) ? [step.id] : [],
  );

  function refresh() {
    setSelected(null);
    setConfirm([]);
    void commands.clearToolRuns();
    if (availability.data) void steps.refetch();
    else void availability.refetch();
  }

  function start() {
    if (!confirm.length || runs.running) return;
    setStartError('');
    setConfirm([]);
    api.updateTools(confirm).catch((error: Error) => setStartError(error.message));
  }

  function installTopgrade() {
    add([TOPGRADE], 'install');
  }

  return {
    availability,
    steps,
    rows,
    checked,
    selected,
    setSelected,
    confirm,
    setConfirm,
    runs,
    startError,
    preview,
    toggle,
    refresh,
    start,
    install,
    installTopgrade,
  };
}

type State = ReturnType<typeof useSystem>;

export function SystemList({ state, busy }: { state: State; busy: boolean }) {
  const { rows, checked, selected, setSelected, setConfirm, steps, availability, runs, preview } = state;
  const blocked = busy || steps.isFetching || preview.isFetching;
  return (
    <section class="flex min-h-0 grow flex-col">
      <div class="flex items-center gap-2 px-3 py-3">
        <span class="flex grow items-center gap-2 text-sm text-muted" role="status">
          {(steps.isFetching || availability.isFetching) && <BusyRing />}
          {runs.running && progressText(runs)}
          {!runs.running &&
            (steps.isFetching || availability.isFetching ? TEXT.checking : t('{0} selected', checked.length))}
        </span>
        <Button square label={TEXT.scan} disabled={blocked || availability.isFetching} onClick={state.refresh}>
          <Glyph name="refresh" size={14} />
        </Button>
        {runs.running ? (
          <Button disabled={runs.stopping} onClick={() => void commands.stopAfterTool()}>
            {runs.stopping ? TEXT.stopping : TEXT.stop}
          </Button>
        ) : (
          <Button variant="accent" disabled={blocked || checked.length === 0} onClick={() => setConfirm(checked)}>
            {TEXT.run(checked.length)}
          </Button>
        )}
      </div>
      <ul class="min-h-0 grow overflow-y-auto px-1 pb-2" aria-label={t('Topgrade tools')}>
        {rows.map((step) => (
          <li key={step.id ?? step.name} class="motion-rise flex items-center gap-2 px-2 py-0.5">
            <button
              type="button"
              aria-pressed={selected?.name === step.name}
              class="flex min-w-0 grow items-center gap-3 rounded-control p-2 text-left hover:bg-subtle-hover aria-pressed:bg-subtle-selected"
              onClick={() => setSelected(step)}
            >
              <span class="flex size-8 shrink-0 items-center justify-center rounded-control bg-control text-accent">
                <Glyph name={stepIcon(step.name)} size={16} />
              </span>
              <span class="min-w-0">
                <span class="block truncate">{step.name}</span>
                <StepState step={step} run={findRun(runs, step.id)} />
              </span>
            </button>
            <Switch
              label={t('Include {0}', step.name)}
              checked={!!step.id && checked.includes(step.id)}
              disabled={!step.id || !isReady(step.status) || runs.running}
              tooltip={isReady(step.status) ? undefined : TEXT.notReady}
              change={() => {
                if (step.id) state.toggle(step.id);
              }}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** How the tool's update is going, or else whether it can be updated. */
function StepState({ step, run }: { step: TopgradeStep; run?: ToolRun }) {
  const attention = run ? run.state === 'failed' : !isReady(step.status);
  return (
    <span class={`flex items-center gap-1.5 text-xs ${attention ? 'text-caution' : 'text-muted'}`}>
      {run?.state === 'running' && <BusyRing />}
      {run ? stateText(run) : t(step.status)}
    </span>
  );
}

export function SystemDetail({ state, busy }: { state: State; busy: boolean }) {
  const { selected, preview, runs, steps, availability } = state;
  const selectedRun = findRun(runs, selected?.id);
  if (availability.data === false) return <Setup state={state} busy={busy} />;
  return (
    <section class="motion-rise-inside p-8">
      {selected ? (
        <header key={selected.name} class="motion-rise mb-5 flex items-center gap-4">
          <span class="flex size-16 items-center justify-center rounded-card bg-control text-accent">
            <Glyph name={stepIcon(selected.name)} size={30} />
          </span>
          <div>
            <h1 class="text-xl font-semibold">{selected.name}</h1>
            <p class="text-muted">{selectedRun ? stateText(selectedRun) : t(selected.status)}</p>
          </div>
        </header>
      ) : (
        <>
          <h1 class="mb-2 text-xl font-semibold">{TEXT.plan}</h1>
          <p class="mb-4 text-muted">{steps.isSuccess && state.rows.length === 0 ? TEXT.none : TEXT.empty}</p>
        </>
      )}
      {steps.isError && (
        <pre role="alert" class="mb-4 whitespace-pre-wrap text-critical">
          {diagnosticText(steps.error.message)}
        </pre>
      )}
      {selected?.id && isReady(selected.status) && (
        <Button
          variant="accent"
          disabled={busy || steps.isFetching || preview.isFetching}
          onClick={() => state.setConfirm([selected.id!])}
        >
          {TEXT.runOne}
        </Button>
      )}
      {selected && !isReady(selected.status) && <p class="text-muted">{TEXT.notReady}</p>}
      {state.confirm.length > 0 && (
        <div class="motion-rise mt-4 rounded-card border border-line bg-card p-4">
          <p class="mb-3">{TEXT.confirmation}</p>
          <div class="flex gap-2">
            <Button variant="accent" disabled={busy || preview.isFetching} onClick={state.start}>
              {TEXT.run(state.confirm.length)}
            </Button>
            <Button onClick={() => state.setConfirm([])}>{TEXT.cancel}</Button>
          </div>
        </div>
      )}
      {selected?.id && (preview.isFetching || preview.error || preview.data) && (
        <div class="mt-5">
          <h2 class="font-semibold">{TEXT.preview}</h2>
          <pre role="status" class="mt-2 whitespace-pre-wrap break-all text-xs text-muted select-text">
            {preview.isFetching ? TEXT.preparing : (preview.error?.message ?? preview.data?.output)}
          </pre>
        </div>
      )}
      {state.startError && (
        <p role="alert" class="mt-5 text-critical">
          {diagnosticText(state.startError)}
        </p>
      )}
      {selectedRun && selectedRun.state !== 'waiting' && (
        <div class="mt-5">
          <h2 class="font-semibold">{TEXT.log}</h2>
          <ToolLog key={selectedRun.id} run={selectedRun} />
        </div>
      )}
      {!selected && startedRuns(runs).map((run) => <RunRow key={run.id} run={run} />)}
    </section>
  );
}

function Setup({ state, busy }: { state: State; busy: boolean }) {
  return (
    <div class="m-auto max-w-112 space-y-4 p-8">
      <Glyph name="package" size={42} />
      <h1 class="text-xl font-semibold">{TEXT.setup}</h1>
      <p class="text-muted">{TEXT.setupDescription}</p>
      <div class="flex gap-3">
        <Button variant="accent" disabled={busy || isPending(state.install)} onClick={state.installTopgrade}>
          {isPending(state.install) ? TEXT.installing : TEXT.install}
        </Button>
        <Button onClick={() => openUrl('https://github.com/topgrade-rs/topgrade')}>{TEXT.learn}</Button>
      </div>
      {state.install?.state === 'failed' && (
        <p role="alert" class="text-critical">
          {diagnosticText(state.install.message)}
        </p>
      )}
    </div>
  );
}

/** One tool of the run. The running one and those that failed show their log without being asked. */
function RunRow({ run }: { run: ToolRun }) {
  const matters = run.state === 'running' || run.state === 'failed';
  /** Null until the user opens or closes it. */
  const [chosen, setChosen] = useState<boolean | null>(null);
  const shown = chosen ?? matters;
  return (
    <div class="motion-rise mt-2 rounded-card border border-line bg-card p-3">
      <button
        type="button"
        aria-expanded={shown}
        class="flex w-full items-center gap-2 text-left"
        onClick={() => setChosen(!shown)}
      >
        <span class="grow font-semibold">{run.name}</span>
        {run.state === 'running' && <BusyRing />}
        <span class={`text-xs ${run.state === 'failed' ? 'text-caution' : 'text-muted'}`}>{stateText(run)}</span>
      </button>
      {shown && <ToolLog run={run} />}
    </div>
  );
}
