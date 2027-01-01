/**
 * The right pane of the Tools tab: a tool's page like an app's, with Update, what that runs and its log. A running
 * tool can be stopped here, after a warning: unlike the queue's "Stop after this one", that ends it halfway. Without
 * Topgrade the page offers to install it. The work itself is in `src-tauri/src/topgrade/`.
 */
import { openUrl } from '@tauri-apps/plugin-opener';
import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { commands, type Package, type QueueItem, type TopgradeStep } from '../bindings';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { catchFocus } from '../components/focus';
import { Glyph } from '../components/Glyph';
import { InfoBar } from '../components/InfoBar';
import { diagnosticText, t } from '../i18n/language';
import { QueueAction } from '../queue/QueueAction';
import { canAdd } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import { ToolIcon } from './ToolIcon';
import { ToolLog } from './ToolLog';
import { description, isReady, toolName, toolPackage, type Tool } from './tools';
import type { ToolsState } from './useTools';

const TEXT = {
  get empty() {
    return t('Select a tool to see what it runs, or update everything at once.');
  },
  get update() {
    return t('Update');
  },
  get leaveOut() {
    return t('Leave out of "Update all"');
  },
  get include() {
    return t('Include in "Update all"');
  },
  get preview() {
    return t('What it runs');
  },
  get preparing() {
    return t('Preparing preview…');
  },
  get waiting() {
    return t('In the queue');
  },
  get stop() {
    return t('Stop');
  },
  get stopNow() {
    return t('Stop now');
  },
  warning: (name: string) => t('{0} may be left half updated.', name),
  get keep() {
    return t('Keep running');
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
  get learn() {
    return t('Learn more');
  },
};

/** Why a tool can't be updated here, by the states of src-tauri/src/topgrade/steps.rs. */
const REASONS: Record<string, () => string> = {
  'Check failed': () => t("Topgrade couldn't check it. It may have to be running first."),
  'Needs a terminal': () => t('It can only be updated in a terminal.'),
  Unavailable: () => t("Topgrade can't update it on its own."),
};

/** When its install ends, `useQueue` looks for it again. The queue knows this id (`src-tauri/src/shown.rs`). */
const TOPGRADE: Package = {
  id: 'topgrade-rs.topgrade',
  name: 'Topgrade',
  source: 'winget',
  version: '',
  available: null,
};

export function ToolDetail({ state }: { state: ToolsState }) {
  const { available, selected } = state;
  if (available.data === false) return <Setup />;
  if (!selected) return <p class="m-auto max-w-72 text-center text-muted">{TEXT.empty}</p>;
  return (
    <article key={selected.name} class="motion-rise-inside flex flex-col p-8 pt-4">
      {isReady(selected) ? <Updatable tool={selected} state={state} /> : <NotHere step={selected} />}
    </article>
  );
}

function Header({ step, about, children }: { step: TopgradeStep; about?: string; children?: ComponentChildren }) {
  return (
    <header class="flex items-center gap-4">
      <ToolIcon name={step.name} size={64} />
      <div class="min-w-0 grow">
        <h1 class="text-[28px] leading-9 font-semibold wrap-break-word">{toolName(step)}</h1>
        {about && <p class="truncate text-muted">{about}</p>}
      </div>
      {children}
    </header>
  );
}

function NotHere({ step }: { step: TopgradeStep }) {
  return (
    <>
      <Header step={step} />
      <div class="mt-6">
        <InfoBar severity="caution" title={t(step.status)} message={REASONS[step.status]?.() ?? ''} />
      </div>
    </>
  );
}

function Updatable({ tool, state }: { tool: Tool; state: ToolsState }) {
  const { item, confirmed, preview, include, groups } = state;
  const { add } = useQueue();
  const [asking, setAsking] = useState(false);
  const running = item?.state === 'running';
  const leftOut = groups.leftOut.includes(tool);
  const action = useRef<HTMLDivElement>(null);

  // Once it ended there is nothing to stop: the question must not come back by itself when the tool runs again.
  useEffect(() => {
    if (running) return;
    setAsking(false);
    if (asking) catchFocus(action.current);
  }, [running]);

  const keepRunning = () => {
    setAsking(false);
    requestAnimationFrame(() => action.current?.querySelector('button')?.focus());
  };
  return (
    <>
      <Header step={tool} about={description(tool.id)}>
        <div ref={action} tabIndex={-1} class="shrink-0 outline-none">
          {running ? (
            <Button minWidth={80} disabled={asking} onClick={() => setAsking(true)}>
              {TEXT.stop}
            </Button>
          ) : (
            <Button
              variant="accent"
              minWidth={80}
              disabled={!confirmed || !canAdd(item)}
              onClick={() => add([toolPackage(tool)], 'update')}
            >
              {item?.state === 'waiting' ? TEXT.waiting : TEXT.update}
            </Button>
          )}
        </div>
      </Header>
      <Status item={item} />
      {running && asking && <StopQuestion tool={tool} onKeep={keepRunning} />}
      <ToolLog id={tool.id} name={toolName(tool)} running={running} />
      {(!item || item.state === 'waiting') && <Preview preview={preview} />}
      <div class="mt-4 -ml-3">
        <Button variant="link" onClick={() => include(tool.id, leftOut)}>
          {leftOut ? TEXT.include : TEXT.leaveOut}
        </Button>
      </div>
    </>
  );
}

/** How the update goes; nothing while it waits, because the button says so. */
function Status({ item }: { item: QueueItem | undefined }) {
  if (item?.state === 'running') {
    return (
      <p role="status" class="mt-6 flex items-center gap-2">
        <BusyRing />
        {t('Updating…')}
      </p>
    );
  }
  if (item?.state === 'done') {
    return (
      <p role="status" class="mt-6 flex items-center gap-2 text-success">
        <Glyph name="check" size={14} />
        {t('Updated')}
      </p>
    );
  }
  if (item?.state !== 'failed') return null;
  return (
    <div class="mt-6">
      <InfoBar severity="caution" title={diagnosticText(item.message)} />
    </div>
  );
}

/** Asked first, because it ends the update halfway. Works like the Installed tab's `UninstallQuestion`. */
function StopQuestion({ tool, onKeep }: { tool: Tool; onKeep: () => void }) {
  const group = useRef<HTMLDivElement>(null);
  const warning = TEXT.warning(toolName(tool));

  // The first button is the safe one: pressing Enter twice must not stop anything.
  useEffect(() => group.current?.querySelector('button')?.focus(), []);

  return (
    <div
      ref={group}
      role="group"
      aria-label={warning}
      onKeyDown={(event) => event.key === 'Escape' && onKeep()}
      class="motion-rise mt-4 flex flex-wrap items-center gap-3 rounded-card border border-line bg-card px-4 py-3"
    >
      <p class="min-w-50 flex-1 text-caution">{warning}</p>
      <div class="ml-auto flex gap-2">
        <Button onClick={onKeep}>{TEXT.keep}</Button>
        <Button onClick={() => void commands.endTool(tool.id)}>{TEXT.stopNow}</Button>
      </div>
    </div>
  );
}

function Preview({ preview }: { preview: ToolsState['preview'] }) {
  return (
    <>
      <h2 class="mt-8 mb-2 font-semibold">{TEXT.preview}</h2>
      <pre
        role="status"
        class="rounded-card border border-line bg-card p-4 text-xs break-all whitespace-pre-wrap text-muted select-text"
      >
        {preview.error ? diagnosticText(preview.error.message) : (preview.data?.output ?? TEXT.preparing)}
      </pre>
    </>
  );
}

function Setup() {
  return (
    <div class="m-auto max-w-112 p-8">
      <Glyph name="package" size={42} />
      <h1 class="mt-4 text-xl font-semibold">{TEXT.setup}</h1>
      <p class="mt-2 text-muted">{TEXT.setupDescription}</p>
      <QueueAction pkg={TOPGRADE} action="install" text={TEXT.install}>
        <Button onClick={() => openUrl('https://github.com/topgrade-rs/topgrade')}>{TEXT.learn}</Button>
      </QueueAction>
    </div>
  );
}
