/** What a tool prints, line by line while it runs. It keeps showing the newest line until the user scrolls up. */
import { useLayoutEffect, useRef } from 'preact/hooks';
import { t } from '../i18n/language';
import { useToolLog } from './useToolLog';

const TEXT = {
  get title() {
    return t('Log');
  },
  of: (name: string) => t('Log of {0}', name),
  get quiet() {
    return t('Nothing printed yet.');
  },
  get silent() {
    return t('It printed nothing.');
  },
};

/** This close to the end still counts as being there: zoomed text puts the end between two pixels. */
const END_MARGIN = 8;

export function ToolLog({ id, name, running }: { id: string; name: string; running: boolean }) {
  const log = useToolLog(id);
  const text = log?.lines.join('\n').trim();
  const box = useRef<HTMLPreElement>(null);
  const following = useRef(true);

  useLayoutEffect(() => {
    if (following.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [text]);

  function noticeScroll() {
    const { scrollTop, scrollHeight, clientHeight } = box.current!;
    following.current = scrollHeight - clientHeight - scrollTop <= END_MARGIN;
  }

  if (!log) return null;
  return (
    <>
      <h2 class="mt-8 mb-2 font-semibold">{TEXT.title}</h2>
      <pre
        ref={box}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label={TEXT.of(name)}
        onScroll={noticeScroll}
        class="max-h-80 overflow-y-auto rounded-card border border-line bg-card p-4 text-xs break-all whitespace-pre-wrap text-muted select-text"
      >
        {text || (running ? TEXT.quiet : TEXT.silent)}
      </pre>
    </>
  );
}
