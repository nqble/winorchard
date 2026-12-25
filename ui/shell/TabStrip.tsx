/**
 * The tabs above the list (Updates, Installed, Discover, System), drawn like WinUI's SelectorBar: plain text, with a short
 * accent bar under the selected one. Arrow keys move between tabs, as they do in WinUI.
 */
import { t } from '../i18n/language';
export type Tab = 'updates' | 'installed' | 'discover' | 'system';

const TEXT: Record<Tab, string> = {
  get updates() {
    return t('Updates');
  },
  get installed() {
    return t('Installed');
  },
  get discover() {
    return t('Discover');
  },
  get system() {
    return t('System');
  },
};

const TABS: Tab[] = ['updates', 'installed', 'discover', 'system'];

export function TabStrip({
  current,
  onChange,
  showSystem,
}: {
  current: Tab;
  onChange: (tab: Tab) => void;
  showSystem: boolean;
}) {
  const tabs = showSystem ? TABS : TABS.filter((tab) => tab !== 'system');
  const moveBy = (step: number) => {
    const next = tabs[(tabs.indexOf(current) + step + tabs.length) % tabs.length];
    onChange(next);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'ArrowRight') moveBy(1);
    if (event.key === 'ArrowLeft') moveBy(-1);
  };

  return (
    <div role="tablist" class="flex gap-1 px-2 pt-1" onKeyDown={onKeyDown}>
      {tabs.map((tab) => (
        <TabButton key={tab} tab={tab} selected={tab === current} onSelect={() => onChange(tab)} />
      ))}
    </div>
  );
}

function TabButton({ tab, selected, onSelect }: { tab: Tab; selected: boolean; onSelect: () => void }) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={selected}
      tabIndex={selected ? 0 : -1}
      onClick={onSelect}
      class={`relative rounded-control px-3 py-[6px] text-sm hover:bg-subtle-hover ${selected ? '' : 'text-muted'}`}
    >
      {TEXT[tab]}
      {selected && (
        <span class="motion-grow-x absolute bottom-0 left-1/2 h-[3px] w-4 -translate-x-1/2 rounded-full bg-accent" />
      )}
    </button>
  );
}
