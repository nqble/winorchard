/**
 * A message inside a pane, like WinUI's InfoBar: an icon, a bold title and a sentence, tinted by how much it
 * matters. Used for "The last updates didn't finish".
 */
import { Glyph } from './Glyph';

type Severity = 'info' | 'caution';

const LOOKS: Record<Severity, { glyph: 'info' | 'caution'; color: string }> = {
  info: { glyph: 'info', color: 'text-accent' },
  caution: { glyph: 'caution', color: 'text-caution' },
};

export function InfoBar({
  title,
  message,
  severity = 'info',
}: {
  title: string;
  message?: string;
  severity?: Severity;
}) {
  const look = LOOKS[severity];
  return (
    <div role="status" class="motion-rise flex gap-3 rounded-card border border-line bg-card p-3">
      <span class={`pt-[2px] ${look.color}`}>
        <Glyph name={look.glyph} size={16} />
      </span>
      <p>
        <span class="font-semibold">{title}</span> {message && <span class="text-muted">{message}</span>}
      </p>
    </div>
  );
}
