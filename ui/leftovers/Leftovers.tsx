/**
 * What an uninstalled app left behind: `LeftBehindList` is the group at the top of the Installed tab, `Leftovers` the
 * page of one app. It only shows: nothing can be removed here yet.
 */
import { useEffect, useRef } from 'preact/hooks';
import { commands, type LeftBehind, type Leftover, type Package } from '../bindings';
import { useKeepLeftovers } from '../api/queries';
import { AppHeader } from '../components/AppHeader';
import { AppRow } from '../components/AppRow';
import { Button } from '../components/Button';
import { catchFocus } from '../components/focus';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { describeLeftover, groupLeftovers, isInExplorer } from './leftoverState';

type ListProps = { lists: LeftBehind[]; selected: LeftBehind | null; onSelect: (app: Package) => void };

export function LeftBehindList({ lists, selected, onSelect }: ListProps) {
  if (lists.length === 0) return null;
  const count = (n: number) => (n === 1 ? t('1 item') : t('{0} items', n));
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
              detail={count(list.items.length)}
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
  const { unused, data } = groupLeftovers(list.items);
  const isClean = list.items.length === 0;
  const result = useRef<HTMLDivElement>(null);
  // The page takes the place of the app's own, which may have had the focus.
  useEffect(() => catchFocus(result.current), []);
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={list.app} icon={icon} />
      <div ref={result} tabIndex={-1} role="status" class="mt-6 outline-none">
        <p class="flex items-center gap-2 text-success">
          <Glyph name="check" size={14} />
          {t('Uninstalled')}
        </p>
        {isClean && <p class="mt-2 text-muted">{t('Nothing left behind.')}</p>}
      </div>
      {!isClean && (
        <>
          <h2 class="mt-8 font-semibold">{t('Left behind')}</h2>
          <p class="text-muted">{t('This stays unless you delete it yourself.')}</p>
        </>
      )}
      <Group title={t('No longer used')} list={list.number} items={unused} />
      <Group
        title={t('Settings and data')}
        hint={t('May include sign-ins, saved games and your own files.')}
        list={list.number}
        items={data}
      />
      <div class="mt-6">
        <Button
          onClick={() => {
            keep(list.number);
            onClose();
          }}
        >
          {isClean ? t('Close') : t('Keep all')}
        </Button>
      </div>
    </article>
  );
}

type GroupProps = { title: string; hint?: string; list: number; items: Leftover[] };

function Group({ title, hint, list, items }: GroupProps) {
  if (items.length === 0) return null;
  return (
    <section class="mt-4 rounded-card border border-line bg-card px-4 py-3">
      <h3 class="font-semibold">{title}</h3>
      {hint && <p class="text-xs text-muted">{hint}</p>}
      <ul class="mt-1 divide-y divide-line">
        {items.map((item) => (
          <li key={item.number} class="flex flex-wrap items-center gap-x-3 gap-y-1 py-2">
            <div class="min-w-50 flex-1">
              <p class="break-all select-text">{item.place}</p>
              <p class="text-xs text-muted">{describeLeftover(item)}</p>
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
