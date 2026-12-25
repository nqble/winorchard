/**
 * What the queue says about each action: one row per action, so a new one can't be mistaken for an update. Used by
 * `queueState.ts`, `QueueCard.tsx` and `QueueAction.tsx`.
 */
import type { Action, Package } from '../bindings';
import { t } from '../i18n/language.ts';

type Texts = {
  /** The card's title while it runs, and when it was the only app. */
  runningTitle: (name: string) => string;
  doneTitle: (name: string) => string;
  /** In the card's list. */
  runningRow: (pkg: Package) => string;
  doneRow: () => string;
  /** On the app's own page: the button while it runs, and the result below it. */
  running: () => string;
  done: () => string;
};

export const ACTION_TEXTS: Record<Action, Texts> = {
  update: {
    runningTitle: (name) => t('Updating {0}', name),
    doneTitle: (name) => t('{0} is updated', name),
    runningRow: (pkg) => t('Updating to {0}…', pkg.available ?? ''),
    doneRow: () => t('Updated'),
    running: () => t('Updating…'),
    done: () => t('Updated.'),
  },
  install: {
    runningTitle: (name) => t('Installing {0}', name),
    doneTitle: (name) => t('{0} is installed', name),
    runningRow: (pkg) => t('Installing {0}…', pkg.version),
    doneRow: () => t('Installed'),
    running: () => t('Installing…'),
    done: () => t('Installed.'),
  },
  uninstall: {
    runningTitle: (name) => t('Uninstalling {0}', name),
    doneTitle: (name) => t('{0} is uninstalled', name),
    runningRow: () => t('Uninstalling…'),
    doneRow: () => t('Uninstalled'),
    running: () => t('Uninstalling…'),
    done: () => t('Uninstalled.'),
  },
};
