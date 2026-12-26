/**
 * The Installed tab: every app on this PC on the left, with a box to find one, and the selected app on the right. The
 * list is the one each check for updates saves (`useInstalledApps`), so it opens at once. Apps winget's catalog doesn't
 * have are listed too; there is less to say about them. What uninstalled apps left behind is on top (`leftovers/`).
 */
import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { LeftBehind } from '../bindings';
import type { Package } from '../api/client';
import { useInstalledApps, useInstalledIcons, useLeftBehind, usePackageDetails, useUpdates } from '../api/queries';
import { AppHeader } from '../components/AppHeader';
import { AppRow } from '../components/AppRow';
import { BusyRing } from '../components/Busy';
import { catchFocus } from '../components/focus';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { LeftBehindList, Leftovers } from '../leftovers/Leftovers';
import { findList } from '../leftovers/leftoverState';
import { findItem } from '../queue/queueState';
import { RowState } from '../queue/RowState';
import { useQueue } from '../queue/useQueue';
import { DetailsCard } from '../updates/UpdateDetail';
import { versionText } from '../updates/versions';
import { InstalledAction } from './InstalledAction';
import { findApp, isSameApp, listInstalled } from './installedList';

const TEXT = {
  get search() {
    return t('Search installed apps');
  },
  count: (n: number) => (n === 1 ? t('1 app') : t('{0} apps', n)),
  get checking() {
    return t('Checking…');
  },
  get empty() {
    return t('No apps found.');
  },
  get listLabel() {
    return t('Installed apps');
  },
  get choose() {
    return t('Select an app to see its details.');
  },
  get installed() {
    return t('Installed');
  },
  get available() {
    return t('Available');
  },
  get source() {
    return t('Source');
  },
  get store() {
    return t('Microsoft Store');
  },
  get noSource() {
    return t("Not in winget's catalog");
  },
  get details() {
    return t('Details');
  },
};

const NO_APPS: Package[] = [];
const NO_LISTS: LeftBehind[] = [];

/** `active`: whether the tab is open. Icons for every app take a moment to read, so they wait until then. */
export function useInstalled(active: boolean) {
  const [typed, setTyped] = useState('');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const apps = useInstalledApps().data;
  const lists = useLeftBehind(active).data ?? NO_LISTS;
  // An app with a list is gone, also while the saved list of apps still has it.
  const all = useMemo(
    () => listInstalled(apps?.values() ?? NO_APPS, '').filter((app) => !findList(lists, app.id)),
    [apps, lists],
  );
  const listed = useMemo(() => listInstalled(all, typed), [all, typed]);
  const icons = useInstalledIcons(active ? all : NO_APPS).data;
  const selected = useMemo(() => (selectedId ? findApp(all, selectedId) : null), [all, selectedId]);
  // The selected app was uninstalled and left the list; its page then says so until another app is picked.
  const lastSelected = useRef(selected);
  if (selected) lastSelected.current = selected;
  const last = lastSelected.current;
  const left = selectedId ? findList(lists, selectedId) : null;
  const removed = !selected && selectedId && last && isSameApp(last.id, selectedId) ? last : null;
  return { typed, setTyped, lists, left, removed, selected, setSelectedId, all, listed, icons };
}

type InstalledState = ReturnType<typeof useInstalled>;

export function InstalledList({ state }: { state: InstalledState }) {
  const { typed, setTyped, listed, selected, setSelectedId, icons } = state;
  const { queue } = useQueue();
  return (
    <section class="flex min-h-0 grow flex-col">
      <div class="px-3 py-2">
        <input
          type="search"
          aria-label={TEXT.search}
          placeholder={TEXT.search}
          value={typed}
          onInput={(event) => setTyped(event.currentTarget.value)}
          class="h-8 w-full rounded-control border border-control-line bg-control px-2 text-sm"
        />
      </div>
      <div class="min-h-0 grow overflow-y-auto">
        <LeftBehindList
          lists={state.lists.filter((list) => list.items.length > 0 || list.removed.length > 0)}
          selected={state.left}
          onSelect={(app) => setSelectedId(app.id)}
        />
        <ListStatus state={state} />
        <ul class="px-1 pb-2" aria-label={TEXT.listLabel}>
          {listed.map((pkg) => {
            const item = findItem(queue, pkg);
            return (
              <li key={pkg.id} class="py-[2px]">
                <AppRow
                  pkg={pkg}
                  icon={icons?.[pkg.id.toLowerCase()]}
                  detail={versionText(pkg.version)}
                  selected={pkg.id === selected?.id}
                  onSelect={() => setSelectedId(pkg.id)}
                >
                  {item && <RowState item={item} />}
                </AppRow>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}

/** How many apps are listed. The very first check has to end before there are any. */
function ListStatus({ state }: { state: InstalledState }) {
  const checking = useUpdates().isFetching && state.all.length === 0;
  const text = state.listed.length > 0 ? TEXT.count(state.listed.length) : TEXT.empty;
  return (
    <p role="status" class="flex items-center gap-2 px-4 pb-1 text-xs text-muted">
      {checking && <BusyRing />}
      {checking ? TEXT.checking : text}
    </p>
  );
}

export function InstalledDetail({ state }: { state: InstalledState }) {
  const { selected, left, removed, icons } = state;
  if (left) return <Leftovers key={left.number} list={left} onClose={() => state.setSelectedId(null)} />;
  if (!selected && removed) return <Removed app={removed} />;
  if (!selected) return <Message look="text-center text-muted">{TEXT.choose}</Message>;
  const icon = icons?.[selected.id.toLowerCase()];
  // Keyed by app, so one app's result doesn't show on the next.
  return selected.source ? (
    <CatalogApp key={selected.id} pkg={selected} icon={icon} />
  ) : (
    <OtherApp key={selected.id} pkg={selected} icon={icon} />
  );
}

function CatalogApp({ pkg, icon }: { pkg: Package; icon?: string }) {
  const details = usePackageDetails(pkg);
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={pkg} icon={icon} publisher={details.data?.publisher} />
      <Facts pkg={pkg} source={pkg.source === 'msstore' ? TEXT.store : pkg.source} />
      <InstalledAction installed={pkg} />
      <h2 class="mt-8 mb-2 font-semibold">{TEXT.details}</h2>
      <DetailsCard pkg={pkg} details={details.data} loading={details.isPending} failed={details.isError} />
    </article>
  );
}

/** Installed without winget, and winget doesn't know it: there are no details and no updates to offer. */
function OtherApp({ pkg, icon }: { pkg: Package; icon?: string }) {
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={pkg} icon={icon} />
      <Facts pkg={pkg} source={TEXT.noSource} />
      <InstalledAction installed={pkg} />
    </article>
  );
}

function Removed({ app }: { app: Package }) {
  return (
    <Message look="flex items-center gap-2 text-success">
      <Glyph name="check" size={14} />
      {t('{0} is uninstalled', app.name)}
    </Message>
  );
}

/** A line in the middle of the pane. It may take the place of a page that had the focus, so it catches that. */
function Message({ look, children }: { look: string; children: ComponentChildren }) {
  const message = useRef<HTMLParagraphElement>(null);
  useEffect(() => catchFocus(message.current), []);
  return (
    <p ref={message} tabIndex={-1} role="status" class={`motion-rise m-auto p-6 outline-none ${look}`}>
      {children}
    </p>
  );
}

function Facts({ pkg, source }: { pkg: Package; source: string }) {
  return (
    <dl class="mt-6 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
      <dt class="text-muted">{TEXT.installed}</dt>
      <dd>{versionText(pkg.version, true)}</dd>
      {pkg.available && (
        <>
          <dt class="text-muted">{TEXT.available}</dt>
          <dd class="font-semibold">{pkg.available}</dd>
        </>
      )}
      <dt class="text-muted">{TEXT.source}</dt>
      <dd>{source}</dd>
    </dl>
  );
}
