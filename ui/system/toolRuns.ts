/**
 * What a run of the System tab's tools means for a screen (src-tauri/src/topgrade/runs.rs): how far it is, how one
 * tool is doing, and whether something is left to read. Pure logic, used by `System.tsx` and `shell/useBackground.ts`.
 */
import type { RunState, ToolRun, ToolRunsView } from '../bindings';
import { t } from '../i18n/language.ts';

export const NO_RUNS: ToolRunsView = { revision: 0, items: [], running: false, stopping: false };

const STATES: Record<RunState, () => string> = {
  waiting: () => t('Waiting'),
  running: () => t('Updating…'),
  done: () => t('Completed'),
  failed: () => t('Failed'),
  stopped: () => t('Stopped'),
};

export function stateText(run: ToolRun): string {
  return STATES[run.state]();
}

/** Answers can arrive out of order: an older picture never replaces a newer one. */
export function newerRuns(current: ToolRunsView, next: ToolRunsView): ToolRunsView {
  return next.revision >= current.revision ? next : current;
}

export function findRun(runs: ToolRunsView, id: string | null | undefined): ToolRun | undefined {
  return runs.items.find((item) => item.id === id);
}

/** Tools that have something in their log, or will have in a moment. */
export function startedRuns(runs: ToolRunsView): ToolRun[] {
  return runs.items.filter((item) => item.state !== 'waiting');
}

export function progressText(runs: ToolRunsView): string {
  const finished = startedRuns(runs).filter((item) => item.state !== 'running').length;
  return t('{0} of {1} finished', finished, runs.items.length);
}

/** True when the run ended and a tool failed. One the user stopped is no news to them. */
export function runsNeedAttention(runs: ToolRunsView): boolean {
  return !runs.running && runs.items.some((item) => item.state === 'failed');
}

/** One line for the notification area icon, such as "Updating Scoop · 2 of 12 finished". */
export function runsStatus(runs: ToolRunsView): string {
  const now = runs.items.find((item) => item.state === 'running');
  const title = now ? t('Updating {0}', now.name) : t('Working…');
  return runs.items.length > 1 ? `${title} · ${progressText(runs)}` : title;
}
