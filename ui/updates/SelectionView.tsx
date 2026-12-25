/**
 * The right pane of the Updates tab when several apps are selected: how many, one button to update them all, and the
 * apps themselves. After that they are in the queue (`queue/QueueCard.tsx`).
 */
import { AppIcon } from '../components/AppIcon';
import { Button } from '../components/Button';
import { InfoBar } from '../components/InfoBar';
import { t } from '../i18n/language';
import type { Package } from '../api/client';
import { canAdd, findItem } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import { versionText } from './versions';

const TEXT = {
  selected: (n: number) => t('{0} apps selected', n),
  get ready() {
    return t('One after another, with one Windows prompt. Runtimes go last.');
  },
  update: (n: number) => t('Update {0} apps', n),
  get interruptedTitle() {
    return t("The last updates didn't finish");
  },
  interruptedMessage: (n: number) =>
    t(
      'WinOrchard was closed, probably by an installer that replaces files it uses. The {0} remaining apps are selected: press Update to carry on.',
      n,
    ),
};

type Props = {
  selected: Package[];
  icons?: Partial<Record<string, string>>;
  interrupted: boolean;
};

export function SelectionView({ selected, icons, interrupted }: Props) {
  const { queue, add } = useQueue();
  const left = selected.filter((pkg) => canAdd(findItem(queue, pkg)));
  return (
    <article class="motion-rise-inside flex flex-col p-8 pt-4">
      <h1 class="text-[28px] leading-9 font-semibold">{TEXT.selected(selected.length)}</h1>
      <p class="mt-1 text-muted">{TEXT.ready}</p>
      {interrupted && queue.items.length === 0 && (
        <div class="mt-4">
          <InfoBar title={TEXT.interruptedTitle} message={TEXT.interruptedMessage(selected.length)} />
        </div>
      )}
      <div class="mt-4">
        <Button variant="accent" disabled={left.length === 0} onClick={() => add(left, 'update')}>
          {TEXT.update(left.length || selected.length)}
        </Button>
      </div>
      <ul class="mt-4 flex flex-col gap-1">
        {selected.map((pkg) => (
          <li key={pkg.id} class="flex items-center gap-3 px-2 py-[6px]">
            <AppIcon name={pkg.name} id={pkg.id} icon={icons?.[pkg.id.toLowerCase()]} />
            <div class="min-w-0">
              <p class="truncate">{pkg.name}</p>
              <p class="truncate text-xs text-muted">{`${versionText(pkg.version)}  →  ${pkg.available ?? ''}`}</p>
            </div>
          </li>
        ))}
      </ul>
    </article>
  );
}
