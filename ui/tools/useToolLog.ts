/** One tool's log from its last update, growing while it runs. Null when it had none since WinOrchard started. */
import { useEffect, useState } from 'preact/hooks';
import { commands, events, type LogPart } from '../bindings';
import { addPart } from './logParts';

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
