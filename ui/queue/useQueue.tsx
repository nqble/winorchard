/**
 * The window's view of the queue of updates, installs and uninstalls. The queue lives in Rust (src-tauri/src/queue/), which sends
 * the whole of it after every change; nothing is worked out here, so a window that is opened again shows the same.
 * `QueueProvider` (in main.tsx) shares it with every screen.
 */
import { useQueryClient } from '@tanstack/react-query';
import { createContext, type ComponentChildren } from 'preact';
import { useContext, useEffect, useMemo, useRef, useState } from 'preact/hooks';
import {
  commands,
  events,
  type Action,
  type Package,
  type QueueItem,
  type QueueView,
  type Shortcuts,
} from '../bindings';
import { savedShortcuts } from '../settings/preferences';
import { isTool } from '../tools/tools';
import { EMPTY_QUEUE, newer, settledAndGone } from './queueState';

export type QueueControls = {
  queue: QueueView;
  /** Whether the card shows its list. */
  expanded: boolean;
  setExpanded: (expanded: boolean) => void;
  /** `shortcuts`: what the apps may add; without it, the settings decide. */
  add: (packages: Package[], action: Action, shortcuts?: Shortcuts) => void;
  retry: (items: QueueItem[]) => void;
  remove: (pkg: Package) => void;
  /** Lets the running app finish and drops the rest. */
  stop: () => void;
  clearFinished: () => void;
};

/** `elevate`: the setting for one administrator prompt, read when apps are added. */
function useQueueState(elevate: () => boolean): QueueControls {
  const [queue, setQueue] = useState(EMPTY_QUEUE);
  const [expanded, setExpanded] = useState(false);
  useRefreshWhenDone(queue);
  useForgetSettled(queue);
  useShowLeftBehind(queue);

  useEffect(() => {
    const show = (next: QueueView) => setQueue((current) => newer(current, next));
    const unlisten = events.queueChanged.listen(({ payload }) => show(payload));
    // Only once it listens, so no change can fall in between.
    void unlisten.then(() => commands.queue()).then(show);
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  const empty = queue.items.length === 0;
  useEffect(() => {
    if (empty) setExpanded(false);
  }, [empty]);

  return useMemo(() => {
    const add = (packages: Package[], action: Action, shortcuts = savedShortcuts()) => {
      if (packages.length > 1) setExpanded(true);
      void commands.addToQueue(packages, action, elevate(), shortcuts);
    };
    return {
      queue,
      expanded,
      setExpanded,
      add,
      retry: (items) => {
        const updates = items.filter((item) => item.action === 'update').map((item) => item.pkg);
        if (updates.length > 0) add(updates, 'update');
        for (const item of items) {
          if (item.action !== 'update') add([item.pkg], item.action, item.shortcuts);
        }
      },
      remove: (pkg) => void commands.removeFromQueue(pkg.id, pkg.source),
      stop: () => void commands.stopQueue(),
      clearFinished: () => void commands.clearFinished(),
    };
  }, [queue, expanded, elevate]);
}

/**
 * When the queue is through, asks winget again: updated apps drop off the list, installed ones are marked. Tools aren't
 * winget's, so after only those there is nothing to ask.
 */
function useRefreshWhenDone({ running, items }: QueueView) {
  const client = useQueryClient();
  const wasRunning = useRef(false);
  useEffect(() => {
    if (wasRunning.current && !running && items.some((item) => !isTool(item.pkg))) {
      void client.invalidateQueries({ queryKey: ['updates'] });
      void client.invalidateQueries({ queryKey: ['installed'] });
      void client.invalidateQueries({ queryKey: ['topgrade-available'] });
    }
    wasRunning.current = running;
  }, [running, client]);
}

/**
 * The queue's marks keep an updated or uninstalled app from being offered again. If the app leaves the queue before winget has
 * answered, the list still has it, so it leaves the list too; the answer then decides.
 */
function useForgetSettled(queue: QueueView) {
  const client = useQueryClient();
  const before = useRef(queue);
  useEffect(() => {
    const gone = settledAndGone(before.current, queue);
    before.current = queue;
    if (gone.length === 0 || client.isFetching({ queryKey: ['updates'] }) === 0) return;
    const isGone = (pkg: Package) => gone.some((updated) => updated.id === pkg.id && updated.source === pkg.source);
    client.setQueryData<Package[]>(['updates'], (list) => list?.filter((pkg) => !isGone(pkg)));
  }, [queue, client]);
}

/** Each app's page says what it left as soon as that app is done, not only when the whole queue is. */
function useShowLeftBehind({ items }: QueueView) {
  const client = useQueryClient();
  const uninstalled = items.filter((item) => item.action === 'uninstall' && item.state !== 'waiting');
  const states = uninstalled.map((item) => `${item.pkg.id} ${item.state}`).join('\n');
  useEffect(() => {
    if (states) void client.invalidateQueries({ queryKey: ['left-behind'] });
  }, [states, client]);
}

const QueueContext = createContext<QueueControls | null>(null);

export function QueueProvider({ elevate, children }: { elevate: () => boolean; children: ComponentChildren }) {
  return <QueueContext.Provider value={useQueueState(elevate)}>{children}</QueueContext.Provider>;
}

export function useQueue(): QueueControls {
  const controls = useContext(QueueContext);
  if (!controls) throw new Error('useQueue needs a QueueProvider around the app');
  return controls;
}
