/**
 * The main button on an app's page, Update or Install, and below it how that is going. It follows the queue, so it is
 * the same whichever screen started it, and stays right after looking at another app.
 */
import type { ComponentChildren } from 'preact';
import { useRef, useState } from 'preact/hooks';
import type { Action, Package, QueueItem } from '../bindings';
import { BusyBar } from '../components/Busy';
import { Button } from '../components/Button';
import { diagnosticText, t } from '../i18n/language';
import { readPreferences, savedShortcuts } from '../settings/preferences';
import { ACTION_TEXTS } from './actionTexts';
import { canAdd, findItem } from './queueState';
import { ShortcutQuestion } from './ShortcutQuestion';
import { useQueue } from './useQueue';

const TEXT = {
  get waiting() {
    return t('In the queue');
  },
  get restart() {
    return t('Restart Windows to finish.');
  },
};

type Props = {
  pkg: Package;
  action: Action;
  text: string;
  label?: string;
  /** Something that can't run beside it is going on. */
  busy: boolean;
  /** More buttons beside the main one. */
  children?: ComponentChildren;
};

export function QueueAction({ pkg, action, text, label, busy, children }: Props) {
  const { queue, add } = useQueue();
  const [asking, setAsking] = useState(false);
  const buttons = useRef<HTMLDivElement>(null);
  const item = findItem(queue, pkg);
  const state = item?.state;
  // An app that was just installed is on its Update page already.
  const texts = ACTION_TEXTS[item?.action ?? action];
  const buttonText = state === 'waiting' ? TEXT.waiting : state === 'running' ? texts.running() : text;
  const canStart = canAdd(item);

  function start() {
    // Microsoft Store apps are always in the Start menu and never on the desktop, so there is nothing to ask.
    const ask = action === 'install' && pkg.source !== 'msstore' && readPreferences().askShortcuts;
    if (ask) setAsking(true);
    else add([pkg], action);
  }

  if (asking) {
    return (
      <ShortcutQuestion
        appName={pkg.name}
        suggested={item?.shortcuts ?? savedShortcuts()}
        onCancel={() => {
          setAsking(false);
          requestAnimationFrame(() => buttons.current?.querySelector('button')?.focus());
        }}
        onInstall={(choice) => {
          setAsking(false);
          add([pkg], action, choice);
        }}
      />
    );
  }

  return (
    <>
      <div ref={buttons} class="mt-6 flex gap-3">
        <Button
          variant="accent"
          minWidth={120}
          label={canStart ? label : undefined}
          disabled={busy || !canStart}
          onClick={start}
        >
          {buttonText}
        </Button>
        {children}
      </div>
      <QueueStatus item={item} />
    </>
  );
}

/** How an app is doing in the queue. The Installed tab shows it for uninstalls too. */
export function QueueStatus({ item }: { item: QueueItem | undefined }) {
  switch (item?.state) {
    case 'running':
      return <BusyBar />;
    case 'done':
      return <Result color="text-success">{ACTION_TEXTS[item.action].done()}</Result>;
    case 'restart':
      return <Result color="text-caution">{TEXT.restart}</Result>;
    case 'failed':
      return <Result color="text-critical">{diagnosticText(item.message ?? '')}</Result>;
    default:
      return null;
  }
}

function Result({ color, children }: { color: string; children: string }) {
  return (
    <p role="status" class={`motion-rise mt-4 rounded-card border border-line bg-card p-3 ${color} select-text`}>
      {children}
    </p>
  );
}
