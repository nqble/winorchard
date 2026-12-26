/** A box to tick, with its text beside it: pressing either ticks it. */
import type { ComponentChildren } from 'preact';

type Props = {
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  children: ComponentChildren;
};

export function Checkbox({ checked, disabled, onChange, children }: Props) {
  return (
    <label class="flex min-w-0 flex-1 items-start gap-3">
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.currentTarget.checked)}
        class="mt-[2px] size-4 shrink-0 accent-accent"
      />
      <span class="min-w-0">{children}</span>
    </label>
  );
}
