/**
 * Puts a tool's log together from the parts the Rust side sends while it runs (src-tauri/src/topgrade/log.rs). Pure
 * logic, used by `ToolLog.tsx`.
 */
import type { LogPart } from '../bindings';

/** The log with what is new in it, or null when a part went missing: then the whole log has to be asked for again. */
export function addPart(log: LogPart, part: LogPart): LogPart | null {
  if (part.revision <= log.revision) return log;
  if (part.revision !== log.revision + 1) return null;
  const kept = log.lines.slice(part.first - log.first, part.from - log.first);
  return { ...part, from: part.first, lines: [...kept, ...part.lines] };
}
