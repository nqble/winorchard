/**
 * Keeps the notification area icon in step with the window: its menu's language, its progress tooltip, and whether
 * the window may be freed when it's closed (src-tauri/src/background.rs decides). Also handles Quit during an update:
 * returns what `QuitPrompt` shows, or null when there is nothing to ask.
 */
import { useEffect, useRef, useState } from 'preact/hooks';
import { commands, events, type QueueView, type ToolRunsView } from '../bindings';
import { t, type Language } from '../i18n/language';
import { describe, queueNeedsAttention } from '../queue/queueState';
import { runsNeedAttention, runsStatus } from '../system/toolRuns';

type Quit = 'no' | 'asking' | 'afterStep';

export type QuitQuestion = { quitting: boolean; onKeepRunning: () => void; onStopAndQuit: () => void };

export function useBackground(
  queue: QueueView,
  tools: ToolRunsView,
  updatingItself: boolean,
  language: Language,
  stopWork: () => void,
): QuitQuestion | null {
  const [quit, setQuit] = useState<Quit>('no');
  const working = queue.running || tools.running || updatingItself;
  const needsAttention = useNeedsAttention(queue, tools);
  const status = statusText(queue, tools, working, needsAttention);

  useEffect(() => {
    void commands.setTrayLabels(t('Open WinOrchard'), t('Quit'));
  }, [language]);

  useEffect(() => {
    const unlisten = events.quitRequested.listen(() => setQuit((now) => (now === 'no' ? 'asking' : now)));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    async function report() {
      await commands.reportActivity({ working, needsAttention, status });
      if (working || quit === 'no') return;
      setQuit('no');
      // Only after the report arrived: Rust asks again for as long as it believes something is running.
      if (quit === 'afterStep') await commands.quitApp();
    }
    void report();
  }, [working, needsAttention, status, quit]);

  if (quit === 'no' || !working) return null;
  return {
    quitting: quit === 'afterStep',
    onKeepRunning: () => setQuit('no'),
    onStopAndQuit: () => {
      stopWork();
      setQuit('afterStep');
    },
  };
}

/** Looks only at the work that ran last; an older failure was on screen already. */
function useNeedsAttention(queue: QueueView, tools: ToolRunsView): boolean {
  const last = useRef<'queue' | 'tools'>('queue');
  if (queue.running) last.current = 'queue';
  else if (tools.running) last.current = 'tools';
  return last.current === 'queue' ? queueNeedsAttention(queue) : runsNeedAttention(tools);
}

function statusText(queue: QueueView, tools: ToolRunsView, working: boolean, needsAttention: boolean): string {
  if (needsAttention) return t('Something needs your attention');
  if (!working) return '';
  if (tools.running) return runsStatus(tools);
  if (!queue.running) return t('Working…');
  const { title, subtitle } = describe(queue);
  return subtitle ? `${title} · ${subtitle}` : title;
}
