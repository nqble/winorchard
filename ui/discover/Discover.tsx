/**
 * The Discover tab, WinUI-style: search and results on the left, the catalog entry on the right. Apps that are already
 * installed (from the list Rust keeps after each check, `useInstalledApps`) say so, and offer Update when a newer
 * version exists, instead of offering to install them again.
 */
import { diagnosticText, t } from '../i18n/language';
import { useState } from 'preact/hooks';
import type { Package } from '../api/client';
import { useInstalledApps, useInstalledIcons, usePackageDetails, useSearchPackages } from '../api/queries';
import { AppHeader } from '../components/AppHeader';
import { AppRow } from '../components/AppRow';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Glyph } from '../components/Glyph';
import { InstalledAction } from '../installed/InstalledAction';
import { QueueAction } from '../queue/QueueAction';
import { DetailsCard } from '../updates/UpdateDetail';
import { versionText } from '../updates/versions';

const TEXT = {
  get search() {
    return t('Search');
  },
  get query() {
    return t('Search apps to install');
  },
  get loading() {
    return t('Searching…');
  },
  get empty() {
    return t('No apps found.');
  },
  get start() {
    return t('Search for an app by name, like VLC or 7-Zip.');
  },
  get choose() {
    return t('Select an app to see its details.');
  },
  get installedLabel() {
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
  get details() {
    return t('Details');
  },
  get install() {
    return t('Install');
  },
};

export function useDiscover() {
  const [input, setInput] = useState('');
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<Package | null>(null);
  const search = useSearchPackages(query);
  const installedApps = useInstalledApps().data;
  const icons = useInstalledIcons(search.data ?? []).data;

  function submit(event?: SubmitEvent) {
    event?.preventDefault();
    const term = input.trim();
    if (!term) return;
    if (query === term) {
      void search.refetch();
    } else {
      setSelected(null);
      setQuery(term);
    }
  }

  return { icons, installedApps, input, setInput, query, selected, setSelected, search, submit };
}

type DiscoverState = ReturnType<typeof useDiscover>;

/** The installed copy of a catalog app, if there is one (winget ids are case-insensitive). */
function installedCopy(state: DiscoverState, pkg: Package): Package | undefined {
  return state.installedApps?.get(pkg.id.toLowerCase());
}

export function DiscoverList({ state }: { state: DiscoverState }) {
  const { input, setInput, search, submit } = state;
  return (
    <section class="flex min-h-0 grow flex-col">
      <form class="flex gap-2 px-3 py-2" onSubmit={submit}>
        <input
          type="search"
          aria-label={TEXT.query}
          placeholder={TEXT.query}
          value={input}
          onInput={(event) => setInput(event.currentTarget.value)}
          class="min-w-0 flex-1 rounded-control border border-control-line bg-control px-2 text-sm"
        />
        <Button square label={TEXT.search} onClick={() => submit()} disabled={!input.trim()}>
          <Glyph name="search" size={14} />
        </Button>
      </form>
      <SearchStatus state={state} />
      <ul class="min-h-0 grow overflow-y-auto px-1 pb-2" aria-label={TEXT.query}>
        {search.data?.map((pkg) => (
          <ResultRow key={JSON.stringify([pkg.source, pkg.id])} pkg={pkg} state={state} />
        ))}
      </ul>
    </section>
  );
}

function SearchStatus({ state }: { state: DiscoverState }) {
  const { search, query } = state;
  if (!query) return <p class="px-4 pt-2 text-sm text-muted">{TEXT.start}</p>;
  if (search.isFetching) {
    return (
      <p role="status" class="flex items-center gap-2 px-4 text-sm text-muted">
        <BusyRing />
        {TEXT.loading}
      </p>
    );
  }
  if (search.isError) {
    return (
      <p role="alert" class="px-4 text-sm text-critical">
        {diagnosticText(search.error.message)}
      </p>
    );
  }
  if (search.data?.length === 0) {
    return (
      <p role="status" class="px-4 text-sm text-muted">
        {TEXT.empty}
      </p>
    );
  }
  return null;
}

function ResultRow({ pkg, state }: { pkg: Package; state: DiscoverState }) {
  return (
    <li class="motion-rise py-[2px]">
      <AppRow
        pkg={pkg}
        icon={state.icons?.[pkg.id.toLowerCase()]}
        detail={rowDetail(pkg)}
        selected={samePackage(state.selected, pkg)}
        onSelect={() => state.setSelected(pkg)}
      >
        {installedCopy(state, pkg) && <span class="shrink-0 text-xs text-muted">{TEXT.installedLabel}</span>}
      </AppRow>
    </li>
  );
}

/** The id, plus the store when it isn't winget's own catalog (most results are, so saying it each time is noise). */
function rowDetail(pkg: Package): string {
  return pkg.source === 'msstore' ? `${pkg.id} · ${TEXT.store}` : pkg.id;
}

function samePackage(a: Package | null | undefined, b: Package): boolean {
  return a?.id === b.id && a.source === b.source;
}

export function DiscoverDetail({ state, busy }: { state: DiscoverState; busy: boolean }) {
  if (!state.selected) {
    if (!state.search.data?.length) return null;
    return <p class="m-auto p-6 text-center text-muted">{TEXT.choose}</p>;
  }
  const pkg = state.selected;
  return (
    <CatalogEntry
      key={JSON.stringify([pkg.source, pkg.id])}
      pkg={pkg}
      installed={installedCopy(state, pkg)}
      busy={busy}
      icon={state.icons?.[pkg.id.toLowerCase()]}
    />
  );
}

type EntryProps = {
  pkg: Package;
  installed: Package | undefined;
  busy: boolean;
  icon?: string;
};

/** Keyed by app, so one app's update result doesn't show on the next. */
function CatalogEntry({ pkg, installed, busy, icon }: EntryProps) {
  const details = usePackageDetails(pkg);
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={pkg} icon={icon} publisher={details.data?.publisher} />
      <dl class="mt-6 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
        {installed && (
          <>
            <dt class="text-muted">{TEXT.installedLabel}</dt>
            <dd>{versionText(installed.version, true)}</dd>
          </>
        )}
        <dt class="text-muted">{TEXT.available}</dt>
        <dd class="font-semibold">{installed?.available ?? pkg.version}</dd>
        <dt class="text-muted">{TEXT.source}</dt>
        <dd>{pkg.source === 'msstore' ? TEXT.store : pkg.source}</dd>
      </dl>
      {installed ? (
        <InstalledAction installed={installed} busy={busy} />
      ) : (
        <QueueAction pkg={pkg} action="install" text={TEXT.install} label={t('Install {0}', pkg.name)} busy={busy} />
      )}
      <h2 class="mt-8 mb-2 font-semibold">{TEXT.details}</h2>
      <DetailsCard pkg={pkg} details={details.data} loading={details.isPending} failed={details.isError} />
    </article>
  );
}
