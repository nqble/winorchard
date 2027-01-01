/**
 * "What's new": a release's notes over the dimmed page, which App.tsx blurs, like WinUI's ContentDialog. It starts below the
 * title bar, so the window can still be moved, minimized, maximized and closed. `useReleaseNotes.ts` decides when.
 */
import { openUrl } from '@tauri-apps/plugin-opener';
import { useEffect, useRef } from 'preact/hooks';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { t, type Language } from '../i18n/language';
import { releaseUrl } from '../project';
import { parseNotes, pieces, type NoteSection, type SectionKind } from './format';
import { scrollDistance } from './scrollKeys';
import type { useReleaseNotes } from './useReleaseNotes';

const TEXT = {
  title: (version: string) => t("What's new in WinOrchard {0}", version),
  get loading() {
    return t('Getting the release notes…');
  },
  get failed() {
    return t("Couldn't get the release notes. Check your connection.");
  },
  get none() {
    return t('No release notes.');
  },
  get retry() {
    return t('Try again');
  },
  get github() {
    return t('View on GitHub');
  },
  get close() {
    return t('Close');
  },
};

const SECTION_NAMES: Record<SectionKind, () => string> = {
  new: () => t('New'),
  improved: () => t('Improved'),
  fixed: () => t('Fixed'),
  performance: () => t('Performance'),
  hood: () => t('Under the hood'),
};

const SECTION_COLORS: Record<SectionKind, string> = {
  new: 'text-accent',
  improved: 'text-success',
  fixed: 'text-critical',
  performance: 'text-caution',
  hood: 'text-muted',
};

/** Asks for the color version of an emoji; without it 🛠 is a plain outline. */
const IN_COLOR = '\uFE0F';

const TITLE_ID = 'release-notes-title';

type Props = { notes: ReturnType<typeof useReleaseNotes>; language: Language };

export function ReleaseNotes({ notes, language }: Props) {
  const dialog = useFocusWhileOpen();
  const text = useRef<HTMLDivElement>(null);

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') return notes.close();
    // Space on a button presses it.
    if (event.key === ' ' && event.target instanceof HTMLButtonElement) return;
    const distance = text.current && scrollDistance(event.key, event.shiftKey, text.current.clientHeight);
    if (!distance) return;
    event.preventDefault();
    text.current?.scrollBy({ top: distance });
  }

  return (
    <div class="motion-fade fixed inset-x-0 top-8 bottom-0 z-10 flex items-center justify-center bg-scrim p-6">
      <div
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby={TITLE_ID}
        tabIndex={-1}
        onKeyDown={onKeyDown}
        class="motion-rise flex max-h-full w-full max-w-140 flex-col overflow-hidden rounded-card border border-control-line bg-dialog shadow-2xl"
      >
        <h1 id={TITLE_ID} class="px-6 pt-6 pb-3 text-xl font-semibold">
          {TEXT.title(notes.version)}
        </h1>
        <div ref={text} class="scroll-fade min-h-0 grow overflow-y-auto px-6 pb-5 wrap-anywhere select-text">
          <Content notes={notes} language={language} />
        </div>
        <footer class="flex justify-end gap-2 border-t border-line bg-layer px-6 py-4">
          {notes.body !== null && (
            <Button variant="link" onClick={() => openUrl(releaseUrl(notes.version))}>
              {TEXT.github}
            </Button>
          )}
          {notes.state === 'failed' && <Button onClick={notes.retry}>{TEXT.retry}</Button>}
          <Button variant="accent" minWidth={120} onClick={notes.close}>
            {TEXT.close}
          </Button>
        </footer>
      </div>
    </div>
  );
}

function Content({ notes, language }: Props) {
  if (notes.state === 'loading') {
    return (
      <p class="flex items-center gap-2 text-muted">
        <BusyRing />
        {TEXT.loading}
      </p>
    );
  }
  if (notes.state === 'failed') return <p role="alert">{TEXT.failed}</p>;
  if (notes.body === null) return <p class="text-muted">{TEXT.none}</p>;

  const { intro, sections } = parseNotes(notes.body, language);
  return (
    <div class="space-y-5">
      {intro.map((line) => (
        <p key={line}>
          <Line text={line} />
        </p>
      ))}
      {sections.map((section) => (
        <Section key={section.kind} section={section} />
      ))}
    </div>
  );
}

function Section({ section }: { section: NoteSection }) {
  return (
    <section>
      <h2 class={`mb-2 font-semibold ${SECTION_COLORS[section.kind]}`}>
        <span aria-hidden="true">{section.icon + IN_COLOR}</span> {SECTION_NAMES[section.kind]()}
        {section.note && <span class="font-normal text-muted"> · {section.note}</span>}
      </h2>
      <ul class="list-disc space-y-2 pl-5 marker:text-faint">
        {section.items.map((item) => (
          <li key={item}>
            <Line text={item} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** One line of Markdown. Built from elements, never as HTML, so a release can't put anything else in the window. */
function Line({ text }: { text: string }) {
  return (
    <>
      {pieces(text).map(({ text: part, style, url }, index) => {
        if (url) {
          return (
            <button key={index} type="button" class="text-accent hover:underline" onClick={() => openUrl(url)}>
              {part}
            </button>
          );
        }
        if (style === 'bold') return <strong key={index}>{part}</strong>;
        if (style === 'code') {
          return (
            <code key={index} class="font-mono text-xs">
              {part}
            </code>
          );
        }
        return part;
      })}
    </>
  );
}

/** Puts the keyboard in the dialog, and back where it was afterwards. App.tsx makes the page behind it inert. */
function useFocusWhileOpen() {
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement;
    dialog.current?.focus();
    return () => {
      // After the page behind is usable again.
      setTimeout(() => before instanceof HTMLElement && before.focus());
    };
  }, []);
  return dialog;
}
