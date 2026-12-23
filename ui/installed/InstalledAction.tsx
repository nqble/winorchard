/** On the page of an app that is on this PC: Update when there is a newer version, a plain note when there isn't. */
import type { Package } from '../api/client';
import { Glyph } from '../components/Glyph';
import { t } from '../i18n/language';
import { QueueAction } from '../queue/QueueAction';
import { findItem } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';

export function InstalledAction({ installed, busy }: { installed: Package; busy: boolean }) {
  const { queue } = useQueue();
  // Shown from the queue until the next check has read the new version.
  if (installed.available || findItem(queue, installed)) {
    const text = installed.available ? t('Update to {0}', installed.available) : t('Installed');
    return <QueueAction pkg={installed} action="update" text={text} busy={busy} />;
  }
  return (
    <p class="mt-6 flex items-center gap-2 text-success">
      <Glyph name="check" size={14} />
      {t('Installed and up to date')}
    </p>
  );
}
