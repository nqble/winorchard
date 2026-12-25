/** A small sign at the end of a list's row of how the app is doing in the queue. The Tools list has words instead. */
import type { ItemState, QueueItem } from '../bindings';
import { BusyRing } from '../components/Busy';
import { Glyph, type GlyphName } from '../components/Glyph';
import { stateText } from './queueState';

export const STATE_LOOKS: Record<Exclude<ItemState, 'running'>, { glyph: GlyphName; color: string }> = {
  waiting: { glyph: 'waiting', color: 'text-muted' },
  done: { glyph: 'check', color: 'text-success' },
  restart: { glyph: 'restart', color: 'text-caution' },
  failed: { glyph: 'caution', color: 'text-critical' },
};

export function RowState({ item }: { item: QueueItem }) {
  const text = stateText(item);
  if (item.state === 'running') {
    return (
      <span class="flex shrink-0" title={text}>
        <BusyRing />
        <span class="sr-only">{text}</span>
      </span>
    );
  }
  const { glyph, color } = STATE_LOOKS[item.state];
  return (
    <span class={`flex shrink-0 ${color}`} title={text}>
      <Glyph name={glyph} size={14} />
      <span class="sr-only">{text}</span>
    </span>
  );
}
