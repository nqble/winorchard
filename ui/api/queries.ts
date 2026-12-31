/**
 * Data the window shows, through TanStack Query: it caches results, tracks loading and errors, and refreshes what
 * an action made stale. Updating and installing go through the queue (queue/useQueue.tsx). One hook per kind of data; screens use only these.
 */
import { QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { commands, type LeftBehind } from '../bindings';
import { api, type Package } from './client';
import { readLastTools, saveLastTools } from '../tools/lastTools';
import { KEEP_LAST_ANSWER, QUERY_DEFAULTS } from './queryDefaults';

export const queryClient = new QueryClient({ defaultOptions: QUERY_DEFAULTS });

const keys = {
  updates: ['updates'] as const,
  details: (pkg: Package) => ['details', pkg.source, pkg.id] as const,
  installed: ['installed'] as const,
  leftBehind: ['left-behind'] as const,
  aiAccess: ['ai-access'] as const,
};

/**
 * At startup: show the last known list at once (from the cache Rust keeps) and check winget behind it, so the
 * window never sits empty for the ~5 seconds a winget check takes.
 */
export async function showCachedUpdates(checkOnLaunch: boolean): Promise<void> {
  const cached = await commands.cachedUpdates().catch(() => []);
  if (queryClient.getQueryData(keys.updates) === undefined) queryClient.setQueryData(keys.updates, cached);
  if (!checkOnLaunch) return;
  void queryClient
    .fetchQuery({ queryKey: keys.updates, queryFn: api.listUpdates, staleTime: 0 })
    .catch(() => undefined);
}

export function useUpdates() {
  return useQuery({
    queryKey: keys.updates,
    queryFn: api.listUpdates,
    enabled: queryClient.getQueryData(keys.updates) !== undefined,
  });
}

/**
 * Publisher, links and description from the catalog; null when winget has none. Kept for the session. winget sometimes
 * fails while it is busy, so it's asked once more.
 */
export function usePackageDetails(pkg: Package) {
  return useQuery({ queryKey: keys.details(pkg), queryFn: () => api.packageDetails(pkg.id, pkg.source), retry: 1 });
}

export function useSearchPackages(query: string) {
  return useQuery({
    queryKey: ['catalog', query],
    queryFn: () => api.searchPackages(query),
    enabled: query.length > 0,
  });
}

/**
 * Installed apps by lower-case id, from the list Rust saves with each check for updates. Read again after every
 * check (the key includes when the updates last arrived), so Discover is current, even on first launch.
 */
export function useInstalledApps() {
  const checkedAt = useQuery({ queryKey: keys.updates, enabled: false }).dataUpdatedAt;
  return useQuery({
    queryKey: [...keys.installed, checkedAt],
    queryFn: async () => new Map((await api.installedApps()).map((pkg) => [pkg.id.toLowerCase(), pkg])),
    staleTime: 0,
    ...KEEP_LAST_ANSWER,
  });
}

/** What to know before uninstalling. Kept while the page is open: the uninstaller takes away what it is read from. */
export function useUninstallFacts(pkg: Package) {
  const queryKey = ['uninstall-facts', pkg.id, pkg.version];
  return useQuery({ queryKey, queryFn: () => api.uninstallFacts(pkg), staleTime: Infinity, gcTime: 0, retry: false });
}

/** What uninstalled apps left behind. Checked again each time the tab opens: any of it may be gone by then. */
export function useLeftBehind(active: boolean) {
  return useQuery({ queryKey: keys.leftBehind, queryFn: api.leftBehind, enabled: active, staleTime: 0 });
}

/** Takes one list off the screen; what is on it stays on the PC. */
export function useKeepLeftovers() {
  const client = useQueryClient();
  return (number: number) => {
    client.setQueryData<LeftBehind[]>(keys.leftBehind, (lists) => lists?.filter((list) => list.number !== number));
    void commands.keepLeftovers(number);
  };
}

/** Removes ticked rows of one list, or puts back all that was removed from it. */
export function useChangeLeftovers(number: number) {
  const client = useQueryClient();
  const show = (now: LeftBehind | null) => {
    if (!now) return client.invalidateQueries({ queryKey: keys.leftBehind });
    client.setQueryData<LeftBehind[]>(keys.leftBehind, (lists) =>
      lists?.map((list) => (list.number === number ? now : list)),
    );
  };
  // A check that began before would bring back what is gone.
  const onMutate = () => client.cancelQueries({ queryKey: keys.leftBehind });
  const remove = useMutation({
    mutationFn: (items: number[]) => api.removeLeftovers(number, items),
    onMutate,
    onSuccess: show,
  });
  const undo = useMutation({ mutationFn: () => api.undoLeftovers(number), onMutate, onSuccess: show });
  return { remove, undo };
}

export function useIsAppOpen(pkg: Package) {
  return useQuery({ queryKey: ['is-app-open', pkg.id], queryFn: () => api.isAppOpen(pkg), gcTime: 0, retry: false });
}

/** Whether AI apps may read WinOrchard, and the program they start for it. */
export function useAiAccess() {
  return useQuery({ queryKey: keys.aiAccess, queryFn: api.aiAccess, staleTime: 0 });
}

export function useSetAiAccess() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: api.setAiAccess,
    onSettled: () => client.invalidateQueries({ queryKey: keys.aiAccess }),
  });
}

export function useTopgradeAvailable(active: boolean) {
  return useQuery({ queryKey: ['topgrade-available'], queryFn: api.topgradeAvailable, enabled: active });
}

/** Looking takes Topgrade seconds, so the last list is shown until then: `isPlaceholderData` says it's that one. */
export function useTopgradeSteps(active: boolean) {
  return useQuery({
    queryKey: ['topgrade-steps'],
    queryFn: async () => {
      const steps = await api.topgradeSteps();
      saveLastTools(steps);
      return steps;
    },
    enabled: active,
    placeholderData: readLastTools,
  });
}

export function useStepPreview(id: string | null | undefined) {
  return useQuery({
    queryKey: ['topgrade-preview', id],
    queryFn: () => api.previewTool(id!),
    enabled: !!id,
  });
}

export function useInstalledIcons(packages: Package[]) {
  const names = Object.fromEntries(packages.map((pkg) => [pkg.id, pkg.name]));
  return useQuery({
    queryKey: ['installed-icons', names],
    queryFn: () => api.installedIcons(names),
    enabled: packages.length > 0,
    ...KEEP_LAST_ANSWER,
  });
}
