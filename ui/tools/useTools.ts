/** What the Tools tab's list (`ToolList.tsx`) and page (`ToolDetail.tsx`) share: the tools found, and the chosen one. */
import { useState } from 'preact/hooks';
import { useStepPreview, useTopgradeAvailable, useTopgradeSteps } from '../api/queries';
import { findItem, withState } from '../queue/queueState';
import { useQueue } from '../queue/useQueue';
import type { Preferences } from '../settings/preferences';
import { groupTools, isReady, isTool, toolPackage } from './tools';

type Choices = Pick<Preferences, 'toolsOff' | 'toolsOn'>;

export function useTools(active: boolean, choices: Choices, include: (id: string, included: boolean) => void) {
  const { queue } = useQueue();
  const available = useTopgradeAvailable(active);
  // Topgrade can't look for tools while it updates one.
  const updating = withState(queue, 'running').some((item) => isTool(item.pkg));
  const steps = useTopgradeSteps(active && available.data === true && !updating);
  // The last list can hold a tool that is gone, so nothing on it can be updated or previewed yet.
  const confirmed = !steps.isPlaceholderData;
  /** A name, because a tool that can't be updated may have no id; or an id, from the queue's card. */
  const [chosen, setChosen] = useState<string | null>(null);

  const found = steps.data ?? [];
  const selected = found.find((step) => step.name === chosen || step.id === chosen) ?? null;
  const item = selected && isReady(selected) ? findItem(queue, toolPackage(selected)) : undefined;
  // Once it runs, its log shows the commands.
  const previewed = active && confirmed && selected && isReady(selected) && (!item || item.state === 'waiting');
  const preview = useStepPreview(previewed ? selected.id : undefined);

  return {
    available,
    steps,
    confirmed,
    updating,
    groups: groupTools(found, choices),
    selected,
    item,
    preview,
    include,
    select: setChosen,
    lookAgain: () => void (available.data ? steps.refetch() : available.refetch()),
  };
}

export type ToolsState = ReturnType<typeof useTools>;
