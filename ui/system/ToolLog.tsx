/**
 * What a tool prints, line by line while it runs. It keeps showing the newest line until the user scrolls up. A
 * running tool can be stopped here, after a warning: unlike "Stop after this step", that ends it halfway.
 */
import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import { commands, type ToolRun } from '../bindings';
import { Button } from '../components/Button';
import { t } from '../i18n/language';
import { useToolLog } from './useToolRuns';

const TEXT = {
  log: (name: string) => t('Log of {0}', name),
  get quiet() {
    return t('Nothing printed yet.');
  },
  get silent() {
    return t('It printed nothing.');
  },
  get stop() {
    return t('Stop now');
  },
  warning: (name: string) => t('{0} may be left half updated.', name),
  get keep() {
    return t('Keep running');
  },
};

/** This close to the end still counts as being there: zoomed text puts the end between two pixels. */
const END_MARGIN = 8;

export function ToolLog({ run }: { run: ToolRun }) {
  const running = run.state === 'running';
  const text = useToolLog(run.id)?.lines.join('\n') ?? '';
  const box = useRef<HTMLPreElement>(null);
  const following = useRef(true);

  useLayoutEffect(() => {
    if (following.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [text]);

  function noticeScroll() {
    const { scrollTop, scrollHeight, clientHeight } = box.current!;
    following.current = scrollHeight - clientHeight - scrollTop <= END_MARGIN;
  }

  return (
    <>
      <pre
        ref={box}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label={TEXT.log(run.name)}
        onScroll={noticeScroll}
        class="mt-2 max-h-80 overflow-y-auto rounded-control border border-line bg-card p-3 text-xs break-all whitespace-pre-wrap text-muted select-text"
      >
        {text || (running ? TEXT.quiet : TEXT.silent)}
      </pre>
      {running && <StopNow run={run} />}
    </>
  );
}

function StopNow({ run }: { run: ToolRun }) {
  const [asking, setAsking] = useState(false);
  if (!asking) {
    return (
      <div class="mt-3">
        <Button onClick={() => setAsking(true)}>{TEXT.stop}</Button>
      </div>
    );
  }
  return (
    <div role="alert" class="mt-3 flex flex-wrap items-center gap-2">
      <p class="mr-2 text-caution">{TEXT.warning(run.name)}</p>
      <Button onClick={() => void commands.endTool(run.id)}>{TEXT.stop}</Button>
      <Button onClick={() => setAsking(false)}>{TEXT.keep}</Button>
    </div>
  );
}
