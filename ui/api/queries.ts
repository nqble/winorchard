/**
 * Data the window shows, through TanStack Query: it caches results, tracks loading and errors, and refreshes what
 * an action made stale. Updating and installing go through the queue (queue/useQueue.tsx). One hook per kind of data; screens use only these.
 */
import { QueryClient, useMutation, useQuery } from '@tanstack/react-query';
import { commands } from '../bindings';
import { api, type Package } from './client';
import { KEEP_LAST_ANSWER, QUERY_DEFAULTS } from './queryDefaults';

export const queryClient = new QueryClient({ defaultOptions: QUERY_DEFAULTS });

const keys = {
  updates: ['updates'] as const,
  details: (pkg: Package) => ['details', pkg.source, pkg.id] as const,
  installed: ['installed'] as const,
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

export function useIsAppOpen(pkg: Package) {
  return useQuery({ queryKey: ['is-app-open', pkg.id], queryFn: () => api.isAppOpen(pkg), gcTime: 0, retry: false });
}

export function useTopgradeAvailable(active: boolean) {
  return useQuery({ queryKey: ['topgrade-available'], queryFn: api.topgradeAvailable, enabled: active });
}

export function useTopgradeSteps(active: boolean) {
  return useQuery({ queryKey: ['topgrade-steps'], queryFn: api.topgradeSteps, enabled: active });
}

export function useStepPreview(id: string | null | undefined) {
  return useQuery({
    queryKey: ['topgrade-preview', id],
    queryFn: () => api.runTopgradeStep(id!, true),
    enabled: !!id,
  });
}

export function useRunTopgradeSteps(stop: { current: boolean }) {
  return useMutation({
    mutationFn: async (ids: string[]) => {
      const results = [];
      for (const id of ids) {
        if (stop.current) break;
        try {
          const result = await api.runTopgradeStep(id, false);
          results.push({ id, ...result });
        } catch (error) {
          results.push({ id, success: false, output: String(error) });
        }
      }
      return results;
    },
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
