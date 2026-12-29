/**
 * The tools found last time, shown while Topgrade looks again. Kept outside the app's memory, because the window
 * forgets everything when it closes. Sample tools are neither saved nor mixed with real ones.
 */
import type { TopgradeStep } from '../bindings';

const KEY = 'winorchard.last-tools';

const sampleMode = () => document.documentElement.dataset.sampleMode === 'true';

export function readLastTools(): TopgradeStep[] | undefined {
  if (sampleMode()) return undefined;
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(saved) && saved.length > 0 && saved.every(isStep) ? saved : undefined;
  } catch {
    return undefined;
  }
}

export function saveLastTools(steps: TopgradeStep[]): void {
  if (!sampleMode()) localStorage.setItem(KEY, JSON.stringify(steps));
}

/** For "Clear all caches". */
export function forgetLastTools(): void {
  localStorage.removeItem(KEY);
}

function isStep(value: unknown): value is TopgradeStep {
  const step = value as TopgradeStep | null;
  return (
    typeof step?.name === 'string' &&
    typeof step.status === 'string' &&
    (step.id === null || typeof step.id === 'string')
  );
}
