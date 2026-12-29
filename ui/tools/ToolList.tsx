/**
 * The left pane of the Tools tab, like the Updates list: the count, a button to look again and "Update all", then the
 * tools. Those left out of "Update all" and those that can't be updated here are folded away below them.
 */
import type { QueueItem, QueueView, TopgradeStep } from '../bindings';
import { BusyRing } from '../components/Busy';
import { Button } from '../components/Button';
import { Fold } from '../components/Fold';
import { Glyph } from '../components/Glyph';
import { diagnosticText, t } from '../i18n/language';
import { canAdd, findItem, isPending, stateText } from '../queue/queueState';
import { STATE_LOOKS } from '../queue/RowState';
import { useQueue } from '../queue/useQueue';
import { ToolIcon } from './ToolIcon';
import { description, isReady, isTool, toolName, toolPackage } from './tools';
import type { ToolsState } from './useTools';

const TEXT = {
  get looking() {
    return t('Looking for tools…');
  },
  count: (n: number) => (n === 1 ? t('1 tool') : t('{0} tools', n)),
  get lookAgain() {
    return t('Look for tools again');
  },
  get updateAll() {
    return t('Update all');
  },
  get none() {
    return t('No tools found.');
  },
  leftOut: (steps: TopgradeStep[]) => t('{0} left out: {1}', steps.length, steps.map(toolName).join(', ')),
  unavailable: (n: number) => t("{0} can't be updated here", n),
};

export function ToolList({ state }: { state: ToolsState }) {
  const { queue, add } = useQueue();
  const { steps, confirmed, available, updating } = state;
  const { included, leftOut, unavailable } = state.groups;
  const looking = steps.isFetching || available.isFetching;
  const left = included.map(toolPackage).filter((pkg) => canAdd(findItem(queue, pkg)));
  const row = (step: TopgradeStep) => <ToolRow key={step.name} step={step} state={state} />;
  if (available.data === false) return null;

  return (
    <section class="flex min-h-0 grow flex-col">
      <div class="flex items-center gap-2 py-3 pr-3 pl-4">
        <span class="flex grow items-center gap-2" role="status">
          {looking && <BusyRing />}
          {looking ? TEXT.looking : (progress(queue) ?? TEXT.count(included.length))}
        </span>
        <Button square label={TEXT.lookAgain} disabled={looking || updating} onClick={state.lookAgain}>
          <Glyph name="refresh" size={14} />
        </Button>
        <Button variant="accent" disabled={!confirmed || left.length === 0} onClick={() => add(left, 'update')}>
          {TEXT.updateAll}
        </Button>
      </div>
      {steps.isError && (
        <p role="alert" class="px-4 whitespace-pre-wrap text-critical">
          {diagnosticText(steps.error.message)}
        </p>
      )}
      {steps.isSuccess && steps.data.length === 0 && <p class="px-4 text-muted">{TEXT.none}</p>}
      <div class="min-h-0 grow overflow-y-auto pb-2">
        <ul aria-label={t('Tools')}>{included.map(row)}</ul>
        <Fold title={TEXT.leftOut(leftOut)} hidden={leftOut.length === 0}>
          {leftOut.map(row)}
        </Fold>
        <Fold title={TEXT.unavailable(unavailable.length)} hidden={unavailable.length === 0}>
          {unavailable.map(row)}
        </Fold>
      </div>
    </section>
  );
}

function ToolRow({ step, state }: { step: TopgradeStep; state: ToolsState }) {
  const { queue } = useQueue();
  const selected = state.selected?.name === step.name;
  const item = isReady(step) ? findItem(queue, toolPackage(step)) : undefined;
  return (
    <li class="motion-rise px-1 py-[2px]">
      <button
        type="button"
        aria-pressed={selected}
        onClick={() => state.select(step.name)}
        class="relative flex min-h-12 w-full items-center gap-3 rounded-control px-3 py-[9px] text-left hover:bg-subtle-hover aria-pressed:bg-subtle-selected"
      >
        {selected && <span class="motion-grow-y absolute left-0 h-4 w-[3px] rounded-full bg-accent" />}
        <ToolIcon name={step.name} />
        <span class="min-w-0 grow">
          <span class="block truncate">{toolName(step)}</span>
          <Detail step={step} item={item} />
        </span>
      </button>
    </li>
  );
}

/** What an update covers, or how the update goes once the tool is in the queue. */
function Detail({ step, item }: { step: TopgradeStep; item?: QueueItem }) {
  if (!item) {
    const text = isReady(step) ? description(step.id) : t(step.status);
    return text ? <span class="block truncate text-xs text-muted">{text}</span> : null;
  }
  if (item.state === 'running') {
    return (
      <span class="flex items-center gap-1.5 text-xs text-muted">
        <BusyRing />
        {stateText(item)}
      </span>
    );
  }
  const { glyph, color } = STATE_LOOKS[item.state];
  return (
    <span class={`flex items-center gap-1.5 text-xs ${color}`}>
      {item.state !== 'waiting' && <Glyph name={glyph} size={12} />}
      {stateText(item)}
    </span>
  );
}

/** "1 of 7 finished" while the queue has tools to update. Apps in it don't count here. */
function progress(queue: QueueView): string | null {
  const tools = queue.items.filter((item) => isTool(item.pkg));
  if (tools.length < 2 || !tools.some(isPending)) return null;
  return t('{0} of {1} finished', tools.filter((item) => !isPending(item)).length, tools.length);
}
