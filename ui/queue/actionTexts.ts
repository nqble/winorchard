/**
 * What the queue says about each action: one row per action, so a new one can't be mistaken for an update. Used by
 * `queueState.ts`, `QueueCard.tsx` and `QueueAction.tsx`.
 */
import type { Action } from '../bindings';
import { t } from '../i18n/language.ts';

type Texts = {
  /** The card's title while it runs, and when it was the only app. */
  runningTitle: (name: string) => string;
  doneTitle: (name: string) => string;
  /** In the lists. */
  doneRow: () => string;
  /** In the lists and on the app's own page while it runs, and the result on that page. */
  running: () => string;
  done: () => string;
};

export const ACTION_TEXTS: Record<Action, Texts> = {
  update: {
    runningTitle: (name) => t('Updating {0}', name),
    doneTitle: (name) => t('{0} is updated', name),
    doneRow: () => t('Updated'),
    running: () => t('Updating…'),
    done: () => t('Updated.'),
  },
  install: {
    runningTitle: (name) => t('Installing {0}', name),
    doneTitle: (name) => t('{0} is installed', name),
    doneRow: () => t('Installed'),
    running: () => t('Installing…'),
    done: () => t('Installed.'),
  },
  uninstall: {
    runningTitle: (name) => t('Uninstalling {0}', name),
    doneTitle: (name) => t('{0} is uninstalled', name),
    doneRow: () => t('Uninstalled'),
    running: () => t('Uninstalling…'),
    done: () => t('Uninstalled.'),
  },
};
