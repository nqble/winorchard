/**
 * The tabs above the list (Updates, Installed, Discover, Tools), drawn like WinUI's SelectorBar: plain text, with a short
 * accent bar under the selected one. Arrow keys, Home and End move between tabs, as they do in WinUI.
 */
import { useRef } from 'preact/hooks';
import { t } from '../i18n/language';
import { tabForKey } from './tabKeys';

export type Tab = 'updates' | 'installed' | 'discover' | 'tools';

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
  get tools() {
    return t('Tools');
  },
};

const TABS: Tab[] = ['updates', 'installed', 'discover', 'tools'];

export function TabStrip({
  current,
  onChange,
  showTools,
}: {
  current: Tab;
  onChange: (tab: Tab) => void;
  showTools: boolean;
}) {
  const tabs = showTools ? TABS : TABS.filter((tab) => tab !== 'tools');
  const strip = useRef<HTMLDivElement>(null);
  const onKeyDown = (event: KeyboardEvent) => {
    const next = tabForKey(event.key, tabs, current);
    if (!next) return;
    event.preventDefault();
    onChange(next);
    strip.current?.querySelectorAll<HTMLElement>('[role=tab]')[tabs.indexOf(next)]?.focus();
  };

  return (
    <div ref={strip} role="tablist" class="flex gap-1 px-2 pt-1" onKeyDown={onKeyDown}>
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
