/** One line that opens into the list behind it. Used by the queue's card and the Tools tab. */
import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';
import { Glyph } from './Glyph';

export function Fold({ title, hidden, children }: { title: string; hidden: boolean; children: ComponentChildren }) {
  const [open, setOpen] = useState(false);
  if (hidden) return null;
  return (
    <section>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        class="flex h-9 w-full items-center gap-3 px-4 text-left -outline-offset-2 hover:bg-subtle-hover"
      >
        <span class="flex w-6 shrink-0 justify-center text-muted">
          <Glyph name={open ? 'down' : 'right'} size={12} />
        </span>
        <span class="min-w-0 truncate">{title}</span>
      </button>
      {open && <ul>{children}</ul>}
    </section>
  );
}
