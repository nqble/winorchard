/**
 * The queue in the bottom right corner: a small card while apps are updated or installed, which opens into the list of
 * them. Closed, only the ring says that something runs; the progress bar is in the open list. It goes by itself when
 * all went well; a failure or a needed restart stays until it is closed. What it says is worked out in `queueState.ts`.
 */
import { useIsMutating } from '@tanstack/react-query';
import { useEffect } from 'preact/hooks';
import { useInstalledIcons } from '../api/queries';
import type { QueueItem, QueueView } from '../bindings';
import { AppIcon } from '../components/AppIcon';
import { BusyBar, BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { diagnosticText, t } from '../i18n/language';
import { describe, endedWell, withState } from './queueState';
import { useQueue } from './useQueue';

const TEXT = {
  get queue() {
    return t('Queue');
  },
  get show() {
    return t('Show the queue');
  },
  get hide() {
    return t('Hide the queue');
  },
  get close() {
    return t('Close');
  },
  get stop() {
    return t('Stop after the running apps');
  },
  get stopHint() {
    return t('Finishes the running apps and removes the rest.');
  },
  retryAll: (n: number) => t('Retry failed ({0})', n),
  get retry() {
    return t('Try again');
  },
  remove: (name: string) => t('Remove {0} from the queue', name),
  get declined() {
    return t('You said No to the Windows prompt, so each app that needs it asks on its own.');
  },
  get waiting() {
    return t('Waiting');
  },
  get updated() {
    return t('Updated');
  },
  get installed() {
    return t('Installed');
  },
  get restart() {
    return t('Restart needed');
  },
  updatingTo: (version: string) => t('Updating to {0}…', version),
  installing: (version: string) => t('Installing {0}…', version),
};

/** How long "Git is updated" stays on screen. */
const GOODBYE_MS = 6000;

/** Room to leave below a page, so the closed card never covers its end. */
export function QueueSpace() {
  const { queue } = useQueue();
  return queue.items.length > 0 ? <div aria-hidden="true" class="h-24 shrink-0" /> : null;
}

export function QueueCard() {
  const { queue, expanded, clearFinished } = useQueue();
  const leaving = endedWell(queue) && !expanded;
  useEffect(() => {
    if (!leaving) return;
    const timer = setTimeout(clearFinished, GOODBYE_MS);
    return () => clearTimeout(timer);
  }, [leaving, queue.revision]);

  if (queue.items.length === 0) return null;
  return (
    <div
      role="region"
      aria-label={TEXT.queue}
      class={`motion-rise fixed right-4 bottom-4 z-10 flex max-h-[calc(100vh-7rem)] flex-col overflow-hidden rounded-card border border-control-line bg-dialog shadow-2xl ${expanded ? 'w-90' : 'w-75'}`}
    >
      <Header queue={queue} />
      {expanded && <List queue={queue} />}
    </div>
  );
}

/** The whole closed card is one button (its `before:` area), so it is easy to hit. */
function Header({ queue }: { queue: QueueView }) {
  const { expanded, setExpanded, clearFinished } = useQueue();
  const { title, subtitle, glyph } = describe(queue);
  const wide = expanded ? '' : 'before:absolute before:inset-0';
  return (
    <header class="relative flex shrink-0 items-center gap-3 py-3 pr-2 pl-4">
      <span class={`flex w-4 shrink-0 justify-center ${glyph === 'check' ? 'text-success' : 'text-caution'}`}>
        {glyph ? <Glyph name={glyph} size={16} /> : <BusyRing />}
      </span>
      <div class="min-w-0 grow" role="status">
        <p class="truncate font-semibold">{title}</p>
        {subtitle && <p class="truncate text-xs text-muted">{subtitle}</p>}
      </div>
      <button
        type="button"
        aria-expanded={expanded}
        aria-label={expanded ? TEXT.hide : TEXT.show}
        title={expanded ? TEXT.hide : TEXT.show}
        onClick={() => setExpanded(!expanded)}
        class={`flex size-8 shrink-0 items-center justify-center rounded-control text-muted hover:bg-subtle-hover ${wide}`}
      >
        <Glyph name={expanded ? 'down' : 'up'} size={12} />
      </button>
      {!queue.running && (
        <button
          type="button"
          aria-label={TEXT.close}
          title={TEXT.close}
          onClick={clearFinished}
          class="relative -ml-2 flex size-8 shrink-0 items-center justify-center rounded-control text-muted hover:bg-subtle-hover"
        >
          <Glyph name="failed" size={12} />
        </button>
      )}
    </header>
  );
}

/** Topgrade runs installers too, so nothing new starts beside it. */
function useTopgradeRuns(): boolean {
  return useIsMutating() > 0;
}

function List({ queue }: { queue: QueueView }) {
  const { stop, retry } = useQueue();
  const icons = useInstalledIcons(queue.items.map((item) => item.pkg)).data;
  const failed = withState(queue, 'failed');
  const canStop = queue.running && withState(queue, 'waiting').length > 0;
  const canRetryAll = !queue.running && failed.length > 1;
  const blocked = useTopgradeRuns();
  return (
    <>
      {queue.running && queue.adminDeclined && <p class="px-4 pb-2 text-xs text-caution">{TEXT.declined}</p>}
      <ul class="min-h-0 overflow-y-auto pb-2">
        {queue.items.map((item) => (
          <Row key={`${item.pkg.source}/${item.pkg.id}`} item={item} icon={icons?.[item.pkg.id.toLowerCase()]} />
        ))}
      </ul>
      {(canStop || canRetryAll) && (
        <footer class="flex shrink-0 justify-end border-t border-line px-4 py-2">
          {canStop && (
            <Button tooltip={TEXT.stopHint} onClick={stop}>
              {TEXT.stop}
            </Button>
          )}
          {canRetryAll && (
            <Button disabled={blocked} onClick={() => retry(failed)}>
              {TEXT.retryAll(failed.length)}
            </Button>
          )}
        </footer>
      )}
    </>
  );
}

function Row({ item, icon }: { item: QueueItem; icon?: string }) {
  const { remove, retry } = useQueue();
  const blocked = useTopgradeRuns();
  const { pkg, state } = item;
  return (
    <li class="flex items-center gap-3 py-2 pr-2 pl-4">
      <AppIcon name={pkg.name} id={pkg.id} size={24} icon={icon} />
      <div class="min-w-0 grow">
        <p class="truncate">{pkg.name}</p>
        <p class={`text-xs ${STATE_COLORS[state]} ${state === 'failed' ? 'select-text' : 'truncate'}`}>
          {stateText(item)}
        </p>
        {state === 'running' && (
          <div class="-mt-2 pr-2">
            <BusyBar />
          </div>
        )}
      </div>
      {state === 'waiting' && (
        <Button square variant="link" label={TEXT.remove(pkg.name)} onClick={() => remove(pkg)}>
          <Glyph name="failed" size={12} />
        </Button>
      )}
      {state === 'failed' && (
        <Button variant="link" disabled={blocked} onClick={() => retry([item])}>
          {TEXT.retry}
        </Button>
      )}
    </li>
  );
}

const STATE_COLORS: Record<QueueItem['state'], string> = {
  waiting: 'text-muted',
  running: 'text-muted',
  done: 'text-success',
  restart: 'text-caution',
  failed: 'text-critical',
};

function stateText({ pkg, action, state, message }: QueueItem): string {
  switch (state) {
    case 'waiting':
      return TEXT.waiting;
    case 'running':
      return action === 'install' ? TEXT.installing(pkg.version) : TEXT.updatingTo(pkg.available ?? '');
    case 'done':
      return action === 'install' ? TEXT.installed : TEXT.updated;
    case 'restart':
      return TEXT.restart;
    case 'failed':
      return diagnosticText(message);
  }
}
