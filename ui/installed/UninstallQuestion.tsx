/**
 * Asked before every uninstall, because it can't be taken back. A strip in the buttons' place, with the focus on Cancel;
 * the lines under the question show only when there is something to know. In a narrow window the buttons go below.
 */
import { useEffect, useRef } from 'preact/hooks';
import type { Package, UninstallFacts } from '../bindings';
import { useIsAppOpen } from '../api/queries';
import { Button } from '../components/Button';
import { Glyph, type GlyphName } from '../components/Glyph';
import { t } from '../i18n/language';

type Props = { app: Package; facts?: UninstallFacts; onUninstall: () => void; onCancel: () => void };

export function UninstallQuestion({ app, facts, onUninstall, onCancel }: Props) {
  // Nobody can say yes before the warning had its chance to show. If the check fails, there is none.
  const { data: isOpen, isPending: isChecking } = useIsAppOpen(app);
  const group = useRef<HTMLDivElement>(null);
  const question = t('Uninstall {0}?', app.name);

  // The first button is Cancel: pressing Enter twice must not uninstall anything.
  useEffect(() => group.current?.querySelector('button')?.focus(), []);

  return (
    <div
      ref={group}
      role="group"
      aria-label={question}
      onKeyDown={(event) => event.key === 'Escape' && onCancel()}
      class="motion-rise mt-6 flex flex-wrap items-center gap-3 rounded-card border border-line bg-card px-4 py-3"
    >
      <div class="min-w-50 flex-1">
        <h2 class="font-semibold">{question}</h2>
        <div role="status" class="text-xs text-muted">
          {isOpen && <Hint glyph="caution" color="text-caution" text={t("It's open. Unsaved work may be lost.")} />}
          {facts?.shared && <Hint glyph="caution" color="text-caution" text={t('Other apps may need it.')} />}
          {facts?.opensWindow && <Hint glyph="info" text={t('Its uninstaller opens a window.')} />}
        </div>
      </div>
      <div class="ml-auto flex gap-2">
        <Button onClick={onCancel}>{t('Cancel')}</Button>
        <Button label={t('Uninstall {0}', app.name)} disabled={isChecking} onClick={onUninstall}>
          {t('Uninstall')}
        </Button>
      </div>
    </div>
  );
}

function Hint({ glyph, color, text }: { glyph: GlyphName; color?: string; text: string }) {
  return (
    <p class="mt-1 flex items-center gap-1.5">
      <span class={color}>
        <Glyph name={glyph} size={12} />
      </span>
      {text}
    </p>
  );
}
