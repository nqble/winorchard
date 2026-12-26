/**
 * What an uninstalled app left behind: `LeftBehindList` is the group at the top of the Installed tab, `Leftovers` the
 * page of one app, where the person ticks what to remove. Rust checks and removes; Undo puts everything back.
 */
import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { commands, type LeftBehind, type Leftover, type Package } from '../bindings';
import { useChangeLeftovers, useKeepLeftovers } from '../api/queries';
import { AppHeader } from '../components/AppHeader';
import { AppRow } from '../components/AppRow';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Checkbox } from '../components/Checkbox';
import { catchFocus } from '../components/focus';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { findItem, isPending } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import {
  canRemove,
  countItems,
  describeLeftover,
  failedText,
  groupLeftovers,
  isInExplorer,
  problemText,
  removedCount,
  removedText,
  tickedAtFirst,
} from './leftoverState';

type ListProps = { lists: LeftBehind[]; selected: LeftBehind | null; onSelect: (app: Package) => void };

export function LeftBehindList({ lists, selected, onSelect }: ListProps) {
  if (lists.length === 0) return null;
  return (
    <section class="px-1 pb-2" aria-labelledby="left-behind">
      <h2 id="left-behind" class="px-3 pb-1 text-xs text-muted">
        {t('Left behind')}
      </h2>
      <ul>
        {lists.map((list) => (
          <li key={list.number} class="py-[2px]">
            <AppRow
              pkg={list.app}
              detail={list.items.length > 0 ? countItems(list.items.length) : removedCount(list.removed.length)}
              selected={list === selected}
              onSelect={() => onSelect(list.app)}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

export function Leftovers({ list, icon, onClose }: { list: LeftBehind; icon?: string; onClose: () => void }) {
  const keep = useKeepLeftovers();
  const { remove, undo } = useChangeLeftovers(list.number);
  const { queue } = useQueue();
  const [ticked, setTicked] = useState(() => tickedAtFirst(list.items));
  const { unused, data } = groupLeftovers(list.items);
  const chosen = list.items.filter((item) => ticked.includes(item.number)).map((item) => item.number);
  const isBusy = remove.isPending || undo.isPending;
  // While the app is being installed again, these may be its new files.
  const isLocked = isBusy || isPending(findItem(queue, list.app));
  // Settings and data have to be chosen again: they came back for a reason.
  const putBack = () =>
    undo.mutate(undefined, { onSuccess: (now) => setTicked((before) => (now ? tickedAtFirst(now.items) : before)) });
  const rows = {
    ticked,
    isLocked,
    onTick: (number: number, on: boolean) =>
      setTicked((before) => (on ? [...before, number] : before.filter((other) => other !== number))),
  };
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={list.app} icon={icon} />
      <Status
        list={list}
        busy={remove.isPending ? 'removing' : undo.isPending ? 'undoing' : null}
        isBack={undo.isSuccess}
      >
        <Button disabled={isLocked} onClick={putBack}>
          {t('Undo')}
        </Button>
      </Status>
      {list.items.length > 0 && <h2 class="mt-8 font-semibold">{t('Left behind')}</h2>}
      <Group title={t('No longer used')} list={list.number} items={unused} {...rows} />
      <Group
        title={t('Settings and data')}
        hint={t('May include sign-ins, saved games and your own files.')}
        list={list.number}
        items={data}
        {...rows}
      />
      <div class="mt-6 flex flex-wrap gap-2">
        {list.items.some(canRemove) && (
          <Button
            variant="accent"
            disabled={isLocked || chosen.length === 0}
            onClick={() => {
              undo.reset();
              remove.mutate(chosen);
            }}
          >
            {chosen.length === 0 ? t('Remove') : t('Remove {0}', countItems(chosen.length))}
          </Button>
        )}
        <Button
          disabled={isBusy}
          onClick={() => {
            keep(list.number);
            onClose();
          }}
        >
          {list.items.some(canRemove) && list.removed.length === 0 ? t('Keep all') : t('Close')}
        </Button>
      </div>
    </article>
  );
}

type StatusProps = {
  list: LeftBehind;
  busy: 'removing' | 'undoing' | null;
  /** Undo has run; what it couldn't put back is still in `list.removed`. */
  isBack: boolean;
  /** The Undo button. */
  children: ComponentChildren;
};

/** Where things stand: uninstalled, then what was removed, with Undo. */
function Status({ list, busy, isBack, children }: StatusProps) {
  const text = useRef<HTMLDivElement>(null);
  // The page takes the place of the app's own, and its buttons come and go: whichever had the focus may be gone.
  useEffect(() => catchFocus(text.current), [list, busy]);
  const isClean = list.items.length === 0 && list.removed.length === 0;
  const failed = busy ? '' : failedText(list);
  return (
    <div class="mt-6">
      <div ref={text} tabIndex={-1} role="status" class="outline-none">
        <p class="flex items-center gap-2 text-success">
          <Glyph name="check" size={14} />
          {t('Uninstalled')}
        </p>
        {isClean && <p class="mt-2 text-muted">{t('Nothing left behind.')}</p>}
        {busy && (
          <p class="mt-2 flex items-center gap-2">
            <BusyRing />
            {busy === 'removing' ? t('Removing…') : t('Putting back…')}
          </p>
        )}
        {!busy && list.removed.length > 0 && <p class="mt-2">{removedText(list.removed)}</p>}
        {!busy && isBack && list.removed.length === 0 && <p class="mt-2">{t('Everything is back.')}</p>}
        {failed && <Caution text={failed} />}
      </div>
      {!busy && list.removed.length > 0 && (
        <>
          <NotBack items={list.removed.filter((item) => item.problem)} />
          <div class="mt-2">{children}</div>
        </>
      )}
    </div>
  );
}

/** What Undo couldn't put back, and why. */
function NotBack({ items }: { items: Leftover[] }) {
  if (items.length === 0) return null;
  return (
    <ul class="mt-2 divide-y divide-line rounded-card border border-line bg-card px-4 py-1">
      {items.map((item) => (
        <li key={item.number} class="py-2">
          <p class="break-all select-text">{item.place}</p>
          {item.problem && <Caution text={problemText(item.problem)} />}
        </li>
      ))}
    </ul>
  );
}

type GroupProps = {
  title: string;
  hint?: string;
  list: number;
  items: Leftover[];
  ticked: number[];
  isLocked: boolean;
  onTick: (number: number, on: boolean) => void;
};

function Group({ title, hint, list, items, ticked, isLocked, onTick }: GroupProps) {
  if (items.length === 0) return null;
  return (
    <section class="mt-4 rounded-card border border-line bg-card px-4 py-3">
      <h3 class="font-semibold">{title}</h3>
      {hint && <p class="text-xs text-muted">{hint}</p>}
      <ul class="mt-1 divide-y divide-line">
        {items.map((item) => (
          <li key={item.number} class="flex flex-wrap items-center gap-x-3 gap-y-1 py-2">
            <div class="flex min-w-50 flex-1">
              {canRemove(item) ? (
                <Checkbox
                  checked={ticked.includes(item.number)}
                  disabled={isLocked}
                  onChange={(on) => onTick(item.number, on)}
                >
                  <RowText item={item} />
                </Checkbox>
              ) : (
                <div class="min-w-0">
                  <RowText item={item} />
                </div>
              )}
            </div>
            {isInExplorer(item) && (
              <Button variant="link" onClick={() => void commands.showLeftover(list, item.number)}>
                {t('Show in File Explorer')}
              </Button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** In spans: it may be the text of a tick box. */
function RowText({ item }: { item: Leftover }) {
  return (
    <>
      <span class="block break-all select-text">{item.place}</span>
      <span class="block text-xs text-muted">{describeLeftover(item)}</span>
      {!canRemove(item) && (
        <span class="block text-xs text-muted">{t('Your own files may be in it, so WinOrchard leaves it.')}</span>
      )}
      {item.problem && <Caution text={problemText(item.problem)} />}
    </>
  );
}

function Caution({ text }: { text: string }) {
  return (
    <span class="mt-1 flex items-center gap-1.5 text-xs">
      <span class="text-caution">
        <Glyph name="caution" size={12} />
      </span>
      {text}
    </span>
  );
}
