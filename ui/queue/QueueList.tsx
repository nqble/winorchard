/**
 * The open queue card's list. What needs an answer comes first: failed apps, then those that need a restart. Waiting
 * and finished apps are folded into one line each, so the card stays small however long the queue is. The running app
 * is in the card's title. The card around it is in `QueueCard.tsx`.
 */
import type { ComponentChildren } from 'preact';
import { useRef, useState } from 'preact/hooks';
import { useInstalledIcons } from '../api/queries';
import type { QueueItem, QueueView } from '../bindings';
import { AppIcon } from '../components/AppIcon';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { diagnosticText, t } from '../i18n/language';
import { useToolRuns } from '../system/useToolRuns';
import { ACTION_TEXTS } from './actionTexts';
import { groupItems } from './queueState';
import { useQueue } from './useQueue';

const TEXT = {
  retry: (name: string) => t('Try {0} again', name),
  remove: (name: string) => t('Remove {0} from the queue', name),
  waiting: (n: number) => t('{0} waiting', n),
  done: (n: number) => t('{0} done', n),
  get declined() {
    return t('You said No to the Windows prompt, so each app that needs it asks on its own.');
  },
  get restart() {
    return t('Restart needed');
  },
};

/** Topgrade runs installers too, so nothing new starts beside it. */
export function useTopgradeRuns(): boolean {
  return useToolRuns().running;
}

export function QueueList({ queue }: { queue: QueueView }) {
  const { remove, retry } = useQueue();
  const icons = useInstalledIcons(queue.items.map((item) => item.pkg)).data;
  const blocked = useTopgradeRuns();
  const list = useRef<HTMLDivElement>(null);
  const { attention, waiting, done } = groupItems(queue);

  /** The pressed button leaves with its row, so the keyboard carries on from the list instead of the window's top. */
  const act = (action: () => void) => {
    list.current?.focus();
    action();
  };
  const row = (item: QueueItem, button?: ComponentChildren) => (
    <Row
      key={`${item.pkg.source}/${item.pkg.id}`}
      item={item}
      icon={icons?.[item.pkg.id.toLowerCase()]}
      button={button}
    />
  );
  return (
    <div ref={list} tabIndex={-1} class="min-h-0 overflow-y-auto pb-1 -outline-offset-2">
      {queue.running && queue.adminDeclined && <p class="px-4 pb-2 text-xs text-caution">{TEXT.declined}</p>}
      <ul>
        {attention.map((item) =>
          row(
            item,
            item.state === 'failed' && (
              <Button
                square
                variant="link"
                label={TEXT.retry(item.pkg.name)}
                disabled={blocked}
                onClick={() => act(() => retry([item]))}
              >
                <Glyph name="refresh" />
              </Button>
            ),
          ),
        )}
      </ul>
      <Fold title={TEXT.waiting(waiting.length)} hidden={waiting.length === 0}>
        {waiting.map((item) =>
          row(
            item,
            <Button
              square
              variant="link"
              label={TEXT.remove(item.pkg.name)}
              onClick={() => act(() => remove(item.pkg))}
            >
              <Glyph name="failed" size={12} />
            </Button>,
          ),
        )}
      </Fold>
      <Fold title={TEXT.done(done.length)} hidden={done.length === 0}>
        {done.map((item) => row(item))}
      </Fold>
    </div>
  );
}

/** One line that opens into its apps. */
function Fold({ title, hidden, children }: { title: string; hidden: boolean; children: ComponentChildren }) {
  const [open, setOpen] = useState(false);
  if (hidden) return null;
  return (
    <section>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        class="flex h-9 w-full items-center gap-3 px-4 text-left -outline-offset-2 hover:bg-subtle-hover"
      >
        <span class="flex w-6 shrink-0 justify-center text-muted">
          <Glyph name={open ? 'down' : 'right'} size={12} />
        </span>
        {title}
      </button>
      {open && <ul>{children}</ul>}
    </section>
  );
}

function Row({ item, icon, button }: { item: QueueItem; icon?: string; button?: ComponentChildren }) {
  const { name, id } = item.pkg;
  const { text, look } = result(item);
  return (
    <li class="flex min-h-11 items-center gap-3 py-1.5 pr-2 pl-4">
      <AppIcon name={name} id={id} size={24} icon={icon} />
      <div class="min-w-0 grow">
        <p class="truncate" title={name}>
          {name}
        </p>
        {text && <p class={`text-xs ${look}`}>{text}</p>}
      </div>
      {button}
    </li>
  );
}

/** How an app ended; a waiting one says nothing, because the line above it already does. */
function result({ action, state, message }: QueueItem): { text: string; look: string } {
  if (state === 'failed') return { text: diagnosticText(message), look: 'text-critical select-text' };
  if (state === 'restart') return { text: TEXT.restart, look: 'text-caution' };
  if (state === 'done') return { text: ACTION_TEXTS[action].doneRow(), look: 'text-success' };
  return { text: '', look: '' };
}
