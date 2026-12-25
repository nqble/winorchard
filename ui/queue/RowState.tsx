/** A small sign at the end of a list's row of how the app or tool is doing in the queue. */
import type { ItemState } from '../bindings';
import { BusyRing } from '../components/Busy';
import { Glyph, type GlyphName } from '../components/Glyph';
import { t } from '../i18n/language';

/** The Tools list shows the same looks with words. */
export const STATE_LOOKS: Record<
  Exclude<ItemState, 'running'>,
  { glyph: GlyphName; color: string; text: () => string }
> = {
  waiting: { glyph: 'waiting', color: 'text-muted', text: () => t('Waiting') },
  done: { glyph: 'check', color: 'text-success', text: () => t('Updated') },
  restart: { glyph: 'restart', color: 'text-caution', text: () => t('Restart needed') },
  failed: { glyph: 'caution', color: 'text-critical', text: () => t('Failed') },
};

export function RowState({ state }: { state: ItemState }) {
  if (state === 'running') {
    return (
      <span class="flex shrink-0" title={t('Updating…')}>
        <BusyRing />
        <span class="sr-only">{t('Updating…')}</span>
      </span>
    );
  }
  const { glyph, color, text } = STATE_LOOKS[state];
  return (
    <span class={`flex shrink-0 ${color}`} title={text()}>
      <Glyph name={glyph} size={14} />
      <span class="sr-only">{text()}</span>
    </span>
  );
}
