/**
 * The right pane of the Updates tab, laid out like the WinUI version: the app and its publisher, the installed and
 * new version, Update and "Skip this version" (with the minor "updates itself" choice as a link below them, so it
 * doesn't read as a third main action), then a Details card from the app's catalog entry (description,
 * publisher, links, winget id). How an update goes is `queue/QueueAction.tsx`.
 */
import { t } from '../i18n/language';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { ComponentChildren } from 'preact';
import type { Details, Package } from '../api/client';
import { usePackageDetails } from '../api/queries';
import { AppHeader } from '../components/AppHeader';
import { Button } from '../components/Button';
import { QueueAction } from '../queue/QueueAction';
import { findItem, isPending } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import { versionText } from './versions';

const TEXT = {
  get installed() {
    return t('Installed');
  },
  get available() {
    return t('Available');
  },
  get update() {
    return t('Update');
  },
  get skip() {
    return t('Skip this version');
  },
  get selfUpdating() {
    return t('This app updates itself? Stop listing it');
  },
  get selfUpdatingHint() {
    return t('Hides this app from Updates. Undo it in Settings.');
  },
  get details() {
    return t('Details');
  },
  get publisher() {
    return t('Publisher');
  },
  get website() {
    return t('Website');
  },
  get releaseNotes() {
    return t('Release notes');
  },
  get wingetId() {
    return t('winget ID');
  },
  get loading() {
    return t('Loading details…');
  },
  get notListed() {
    return t('Not listed');
  },
  get failed() {
    return t("Couldn't load the details. Select the app again to retry.");
  },
  get empty() {
    return t("Select an app to see what's new, or update everything at once.");
  },
};

type Actions = {
  busy: boolean;
  icon?: string;
  onSkip: (pkg: Package) => void;
  onSelfUpdating: (pkg: Package) => void;
};

export function UpdateDetail({ pkg, ...actions }: { pkg: Package | null } & Actions) {
  if (!pkg) {
    return <p class="m-auto max-w-72 text-center text-muted">{TEXT.empty}</p>;
  }
  return <Detail key={pkg.id} pkg={pkg} {...actions} />;
}

/** Keyed by app id, so the result of one app's update doesn't show on the next app. */
function Detail({ pkg, icon, busy, onSkip, onSelfUpdating }: { pkg: Package } & Actions) {
  const { queue } = useQueue();
  const pending = isPending(findItem(queue, pkg));
  const details = usePackageDetails(pkg);

  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <AppHeader pkg={pkg} icon={icon} publisher={details.data?.publisher} />

      <dl class="mt-6 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
        <dt class="text-muted">{TEXT.installed}</dt>
        <dd>{versionText(pkg.version, true)}</dd>
        <dt class="text-muted">{TEXT.available}</dt>
        <dd class="font-semibold">{pkg.available}</dd>
      </dl>

      <QueueAction pkg={pkg} action="update" text={TEXT.update} busy={busy}>
        <Button disabled={pending || !pkg.available} onClick={() => onSkip(pkg)}>
          {TEXT.skip}
        </Button>
      </QueueAction>
      <div class="mt-2 -ml-3">
        <Button variant="link" tooltip={TEXT.selfUpdatingHint} disabled={pending} onClick={() => onSelfUpdating(pkg)}>
          {TEXT.selfUpdating}
        </Button>
      </div>

      <h2 class="mt-8 mb-2 font-semibold">{TEXT.details}</h2>
      <DetailsCard pkg={pkg} details={details.data} loading={details.isPending} failed={details.isError} />
    </article>
  );
}

type CardProps = { pkg: Package; details: Details | null | undefined; loading: boolean; failed: boolean };

/** While the catalog entry loads, each value is a placeholder bar and one status line says so, not "Loading…" thrice. */
export function DetailsCard({ pkg, details, loading, failed }: CardProps) {
  const missing = loading ? <Placeholder /> : TEXT.notListed;
  return (
    <section class="rounded-card border border-line bg-card p-4" aria-busy={loading}>
      {loading && (
        <p class="sr-only" role="status">
          {TEXT.loading}
        </p>
      )}
      {failed && (
        <p class="mb-4 text-caution" role="status">
          {TEXT.failed}
        </p>
      )}
      {details?.description && (
        <p class="motion-rise mb-4 wrap-break-word text-muted select-text">{details.description}</p>
      )}
      <dl class="grid grid-cols-[auto_1fr] items-center gap-x-6 gap-y-2">
        {!failed && (
          <>
            <Row label={TEXT.publisher}>{details?.publisher ?? <Faint>{missing}</Faint>}</Row>
            <Row label={TEXT.website}>
              <Link url={details?.website}>{missing}</Link>
            </Row>
            <Row label={TEXT.releaseNotes}>
              <Link url={details?.releaseNotes}>{missing}</Link>
            </Row>
          </>
        )}
        <Row label={TEXT.wingetId}>
          <span class="font-mono text-[13px] font-semibold select-text">{pkg.id}</span>
        </Row>
      </dl>
    </section>
  );
}

function Row({ label, children }: { label: string; children: ComponentChildren }) {
  return (
    <>
      <dt class="text-muted">{label}</dt>
      <dd class="min-w-0 truncate">{children}</dd>
    </>
  );
}

/** A grey bar where a value will appear (WinUI's loading placeholder). */
function Placeholder() {
  return (
    <span aria-hidden="true" class="inline-block h-3 w-32 animate-pulse rounded-control bg-subtle-hover align-middle" />
  );
}

function Faint({ children }: { children: ComponentChildren }) {
  return <span class="text-faint">{children}</span>;
}

/** Shows the address's host (and "…" if there's more), like the WinUI version; the full address is the tooltip. */
function Link({ url, children }: { url: string | null | undefined; children: ComponentChildren }) {
  if (!url) return <Faint>{children}</Faint>;
  const parsed = new URL(url);
  const more = parsed.pathname.length > 1 || parsed.search ? '…' : '';
  return (
    <button type="button" title={url} onClick={() => openUrl(url)} class="text-accent hover:underline">
      {`${parsed.host}${more}`}
    </button>
  );
}
