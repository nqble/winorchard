/**
 * The left pane of the Updates tab, laid out like the WinUI version: the count, a refresh button and "Update all"
 * on one line, then one row per app with WinUI's list look (a pill marks the selected row).
 * Click, Ctrl+click and Shift+click select apps (selection.ts). Selecting a row shows it in the detail pane (`UpdateDetail.tsx`). Data comes from `useUpdates` in api/queries.ts.
 */
import { diagnosticText, t } from '../i18n/language';
import type { Package } from '../api/client';
import type { QueueItem } from '../bindings';
import { useUpdates } from '../api/queries';
import { AppIcon } from '../components/AppIcon';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { canAdd, findItem } from '../queue/queueState';
import { RowState } from '../queue/RowState';
import { useQueue } from '../queue/useQueue';
import { useListMotion } from '../motion/useListMotion';
import type { Modifiers } from './selection';
import { versionText } from './versions';

const TEXT = {
  get checking() {
    return t('Checking…');
  },
  count: (n: number) => (n === 1 ? t('1 update') : t('{0} updates', n)),
  get refresh() {
    return t('Check again');
  },
  get updateAll() {
    return t('Update all');
  },
  get failed() {
    return t("Couldn't check for updates");
  },
  get none() {
    return t('Everything is up to date');
  },
  get listLabel() {
    return t('Apps with updates');
  },
};

type Props = {
  packages: Package[];
  icons?: Partial<Record<string, string>>;
  selectedIds: string[];
  onClick: (pkg: Package, keys: Modifiers) => void;
  onUpdateAll: (packages: Package[]) => void;
};

export function UpdateList({ packages, icons, selectedIds, onClick, onUpdateAll }: Props) {
  const updates = useUpdates();
  const { queue } = useQueue();
  // What is in the queue already, or just went through it, isn't added again.
  const left = packages.filter((pkg) => canAdd(findItem(queue, pkg)));
  const list = useListMotion(packages.map((pkg) => pkg.id));

  return (
    <section class="flex min-h-0 grow flex-col">
      <div class="flex items-center gap-2 py-3 pr-3 pl-4">
        <span class="flex grow items-center gap-2">
          {updates.isFetching && <BusyRing />}
          {updates.isFetching ? TEXT.checking : TEXT.count(packages.length)}
        </span>
        <Button square label={TEXT.refresh} disabled={updates.isFetching} onClick={() => updates.refetch()}>
          <Glyph name="refresh" size={14} />
        </Button>
        <Button variant="accent" disabled={left.length === 0} onClick={() => onUpdateAll(left)}>
          {TEXT.updateAll}
        </Button>
      </div>

      {updates.isError && (
        <p class="px-4 text-sm text-critical">{`${TEXT.failed}: ${diagnosticText(updates.error.message)}`}</p>
      )}
      {updates.isSuccess && packages.length === 0 && <p class="px-4 text-muted">{TEXT.none}</p>}

      <ul ref={list} class="relative min-h-0 grow overflow-y-auto px-1 pb-2" aria-label={TEXT.listLabel}>
        {packages.map((pkg) => (
          <UpdateRow
            key={pkg.id}
            pkg={pkg}
            icon={icons?.[pkg.id.toLowerCase()]}
            selected={selectedIds.includes(pkg.id)}
            item={findItem(queue, pkg)}
            onClick={onClick}
          />
        ))}
      </ul>
    </section>
  );
}

type RowProps = {
  pkg: Package;
  icon?: string;
  selected: boolean;
  item?: QueueItem;
  onClick: (p: Package, keys: Modifiers) => void;
};

function UpdateRow({ pkg, icon, selected, item, onClick }: RowProps) {
  const background = selected ? 'bg-subtle-selected hover:bg-subtle-hover' : 'hover:bg-subtle-hover';
  return (
    <li class="motion-rise py-[2px]">
      <button
        type="button"
        aria-pressed={selected}
        onClick={(event) => onClick(pkg, { ctrl: event.ctrlKey, shift: event.shiftKey })}
        class={`relative flex w-full items-center gap-3 rounded-control px-3 py-[9px] text-left ${background}`}
      >
        {selected && (
          <span class="motion-grow-y absolute top-1/2 left-0 h-4 w-[3px] -translate-y-1/2 rounded-full bg-accent" />
        )}
        <AppIcon name={pkg.name} id={pkg.id} icon={icon} />
        <span class="min-w-0 grow">
          <span class="block truncate" title={pkg.name}>
            {pkg.name}
          </span>
          <span class="block truncate text-xs text-muted">
            {`${versionText(pkg.version)}  →  ${pkg.available ?? ''}`}
          </span>
        </span>
        {item && <RowState item={item} />}
      </button>
    </li>
  );
}
