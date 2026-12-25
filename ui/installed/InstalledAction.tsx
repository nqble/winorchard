/**
 * On the page of an app that is on this PC: Update when there is a newer version, and Uninstall, or why that isn't
 * offered. While the app is being uninstalled, how that is going.
 */
import { useRef, useState } from 'preact/hooks';
import { commands, type Offer, type Package } from '../bindings';
import { useUninstallFacts } from '../api/queries';
import { Button } from '../components/Button';
import { catchFocus } from '../components/focus';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { ACTION_TEXTS } from '../queue/actionTexts';
import { QueueAction, QueueStatus } from '../queue/QueueAction';
import { canAdd, findItem } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import { UninstallQuestion } from './UninstallQuestion';

export function InstalledAction({ installed }: { installed: Package }) {
  // Stays while what is in it changes, so it can hold the focus when the pressed button is gone.
  const area = useRef<HTMLDivElement>(null);
  return (
    <div ref={area} tabIndex={-1} class="outline-none">
      <Actions installed={installed} onConfirmed={() => requestAnimationFrame(() => catchFocus(area.current))} />
    </div>
  );
}

function Actions({ installed, onConfirmed }: { installed: Package; onConfirmed: () => void }) {
  const { queue, add } = useQueue();
  const facts = useUninstallFacts(installed);
  const [asking, setAsking] = useState(false);
  const buttons = useRef<HTMLDivElement>(null);
  const item = findItem(queue, installed);

  if (item?.action === 'uninstall' && !canAdd(item)) {
    const texts = ACTION_TEXTS.uninstall;
    const isWaiting = item.state === 'waiting';
    const text = isWaiting ? t('In the queue') : item.state === 'running' ? texts.running() : texts.doneRow();
    const finishThere = item.state === 'running' && facts.data?.opensWindow;
    return (
      <>
        <div class="mt-6">
          <Button minWidth={120} disabled>
            {text}
          </Button>
        </div>
        <QueueStatus item={item} />
        {finishThere && <p class="mt-4 text-muted">{t("Finish in the uninstaller's window.")}</p>}
      </>
    );
  }

  if (asking) {
    return (
      <UninstallQuestion
        app={installed}
        facts={facts.data}
        onCancel={() => {
          setAsking(false);
          requestAnimationFrame(() => buttons.current?.querySelector<HTMLElement>('[data-uninstall] button')?.focus());
        }}
        onUninstall={() => {
          setAsking(false);
          add([installed], 'uninstall');
          onConfirmed();
        }}
      />
    );
  }

  // Without an answer the button still works: uninstalling checks for itself whether it may.
  const offer = facts.data?.offer ?? 'yes';
  const uninstall = offer === 'yes' && (
    <span data-uninstall>
      <Button
        label={t('Uninstall {0}', installed.name)}
        disabled={facts.isPending || !canAdd(item)}
        onClick={() => setAsking(true)}
      >
        {t('Uninstall')}
      </Button>
    </span>
  );
  // An update is shown from the queue until the next check has read the new version.
  const updates = installed.available !== null || item?.action === 'update' || item?.action === 'install';
  return (
    <div ref={buttons}>
      {updates ? (
        <QueueAction
          pkg={installed}
          action="update"
          text={installed.available ? t('Update to {0}', installed.available) : t('Installed')}
        >
          {uninstall}
        </QueueAction>
      ) : (
        <>
          {installed.source && <UpToDate />}
          {uninstall && <div class="mt-6">{uninstall}</div>}
          <QueueStatus item={item} />
        </>
      )}
      <NotOffered offer={offer} />
    </div>
  );
}

function UpToDate() {
  return (
    <p class="mt-6 flex items-center gap-2 text-success">
      <Glyph name="check" size={14} />
      {t('Installed and up to date')}
    </p>
  );
}

function NotOffered({ offer }: { offer: Offer }) {
  if (offer === 'neededHere') return <p class="mt-6 text-muted">{t('WinOrchard needs this app.')}</p>;
  if (offer !== 'refused') return null;
  return (
    <div class="mt-6 space-y-3">
      <p class="text-muted">{t('Uninstall it in Windows Settings.')}</p>
      <Button onClick={() => void commands.openWindowsApps()}>{t('Open Windows Settings')}</Button>
    </div>
  );
}
