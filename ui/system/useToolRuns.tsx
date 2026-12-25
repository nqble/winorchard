/**
 * The window's view of the tools being updated. The work is in Rust (src-tauri/src/topgrade/runs.rs), which sends the
 * whole picture after every change, so a window that is opened again shows the same. `ToolRunsProvider` (in main.tsx)
 * shares it with every screen.
 */
import { createContext, type ComponentChildren } from 'preact';
import { useContext, useEffect, useState } from 'preact/hooks';
import { commands, events, type LogPart, type ToolRunsView } from '../bindings';
import { addPart } from './logParts';
import { newerRuns, NO_RUNS } from './toolRuns';

const ToolRunsContext = createContext<ToolRunsView>(NO_RUNS);

export function ToolRunsProvider({ children }: { children: ComponentChildren }) {
  const [runs, setRuns] = useState(NO_RUNS);
  useEffect(() => {
    const show = (next: ToolRunsView) => setRuns((current) => newerRuns(current, next));
    const unlisten = events.toolRunsChanged.listen(({ payload }) => show(payload));
    // Only once it listens, so no change can fall in between.
    void unlisten.then(() => commands.toolRuns()).then(show);
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
  return <ToolRunsContext.Provider value={runs}>{children}</ToolRunsContext.Provider>;
}

export function useToolRuns(): ToolRunsView {
  return useContext(ToolRunsContext);
}

/** One tool's log, growing while the tool runs. */
export function useToolLog(id: string): LogPart | null {
  const [log, setLog] = useState<LogPart | null>(null);
  useEffect(() => {
    let current: LogPart | null = null;
    let closed = false;
    const show = (next: LogPart | null) => {
      if (closed) return;
      current = next;
      setLog(next);
    };
    const load = () => commands.toolLog(id).then(show);
    const unlisten = events.toolPrinted.listen(({ payload }) => {
      if (payload.id !== id) return;
      const next = current && addPart(current, payload.part);
      if (next) show(next);
      else void load();
    });
    void unlisten.then(load);
    return () => {
      closed = true;
      void unlisten.then((stop) => stop());
    };
  }, [id]);
  return log;
}
