/** One app in a list where one is selected at a time (Installed, Discover). The Updates list has its own rows. */
import type { ComponentChildren } from 'preact';
import type { Package } from '../api/client';
import { AppIcon } from './AppIcon';

type Props = {
  pkg: Package;
  icon?: string;
  /** The small line under the name. */
  detail: string;
  selected: boolean;
  onSelect: () => void;
  /** At the end of the row. */
  children?: ComponentChildren;
};

export function AppRow({ pkg, icon, detail, selected, onSelect, children }: Props) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={onSelect}
      class="relative flex w-full items-center gap-3 rounded-control px-3 py-[9px] text-left hover:bg-subtle-hover aria-pressed:bg-subtle-selected"
    >
      {selected && <span class="motion-grow-y absolute left-0 h-4 w-[3px] rounded-full bg-accent" />}
      <AppIcon name={pkg.name} id={pkg.id} icon={icon} />
      <span class="min-w-0 grow">
        <span class="block truncate" title={pkg.name}>
          {pkg.name}
        </span>
        <span class="block truncate text-xs text-muted">{detail}</span>
      </span>
      {children}
    </button>
  );
}
