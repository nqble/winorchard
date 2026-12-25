/**
 * The queue in the bottom right corner: a small card while apps and tools are updated or installed, which opens into the list of
 * them (`QueueList.tsx`). It never takes more than 45% of the window's height, so the page behind it stays usable. Closed,
 * only the ring says that something runs; open, a bar shows how far the queue is. It goes by itself when all went well;
 * a failure or a needed restart stays until it is closed. What it says is worked out in `queueState.ts`.
 */
import { useEffect } from 'preact/hooks';
import type { QueueView } from '../bindings';
import { BusyBar, BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { QueueList } from './QueueList';
import { describe, endedWell, finishedCount, withState } from './queueState';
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
    return t('Stop after this one');
  },
  get stopHint() {
    return t('Finishes the current one and removes the rest.');
  },
  retryAll: (n: number) => t('Retry failed ({0})', n),
};

/** How long "Git is updated" stays on screen. */
const GOODBYE_MS = 6000;

/** Room to leave below a page, so the closed card never covers its end. */
export function QueueSpace() {
  const { queue } = useQueue();
  return queue.items.length > 0 ? <div aria-hidden="true" class="h-24 shrink-0" /> : null;
}

/** `onShowTool` opens a tool's page, where its log is. */
export function QueueCard({ onShowTool }: { onShowTool: (id: string) => void }) {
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
      class="motion-rise fixed right-4 bottom-4 z-10 flex max-h-[45vh] w-75 flex-col overflow-hidden rounded-card border border-control-line bg-dialog shadow-2xl"
    >
      <Header queue={queue} />
      {expanded && queue.running && <Progress queue={queue} />}
      {expanded && <QueueList queue={queue} onShowTool={onShowTool} />}
      {expanded && <Footer queue={queue} />}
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
        <p class="line-clamp-2 font-semibold" title={title}>
          {title}
        </p>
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

/** How far the queue is. One app alone can't be counted, so its bar only shows that it runs. */
function Progress({ queue }: { queue: QueueView }) {
  const total = queue.items.length;
  if (total === 1) {
    return (
      <div class="-mt-4 shrink-0 px-4 pb-3">
        <BusyBar />
      </div>
    );
  }
  return (
    <div aria-hidden="true" class="mx-4 mb-2 h-1 shrink-0 overflow-hidden rounded-full bg-control-line">
      <div
        class="h-full w-full origin-left rounded-full bg-accent"
        style={{ transform: `scaleX(${finishedCount(queue) / total})` }}
      />
    </div>
  );
}

function Footer({ queue }: { queue: QueueView }) {
  const { stop, retry } = useQueue();
  const failed = withState(queue, 'failed');
  const canStop = queue.running && withState(queue, 'waiting').length > 0;
  const canRetryAll = !queue.running && failed.length > 1;
  if (!canStop && !canRetryAll) return null;
  return (
    <footer class="flex shrink-0 justify-end border-t border-line px-4 py-2">
      {canStop ? (
        <Button tooltip={TEXT.stopHint} onClick={stop}>
          {TEXT.stop}
        </Button>
      ) : (
        <Button onClick={() => retry(failed)}>{TEXT.retryAll(failed.length)}</Button>
      )}
    </footer>
  );
}
