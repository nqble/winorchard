/**
 * The window's way to the Rust side. `bindings.ts` is generated from the Rust commands (tauri-specta, written when
 * a development build starts); this file turns its `{ status, data | error }` results into plain values or thrown
 * errors, which is what TanStack Query expects. Queries and mutations built on it are in `queries.ts`.
 */
import { commands, type Package } from '../bindings';

type Result<T> = { status: 'ok'; data: T } | { status: 'error'; error: string };

async function unwrap<T>(call: Promise<Result<T>>): Promise<T> {
  const result = await call;
  if (result.status === 'error') throw new Error(result.error);
  return result.data;
}

export const api = {
  aiAccess: () => unwrap(commands.aiAccess()),
  setAiAccess: (on: boolean) => unwrap(commands.setAiAccess(on)),
  installedIcons: (names: Record<string, string>) => unwrap(commands.installedIcons(names)),
  topgradeAvailable: () => commands.topgradeAvailable(),
  topgradeSteps: () => unwrap(commands.topgradeSteps()),
  previewTool: (id: string) => unwrap(commands.previewTool(id)),
  listUpdates: () => unwrap(commands.listUpdates()),
  searchPackages: (query: string) => unwrap(commands.searchPackages(query)),
  installedApps: () => commands.installedApps(),
  uninstallFacts: (pkg: Package) => unwrap(commands.uninstallFacts(pkg)),
  leftBehind: () => unwrap(commands.leftBehind()),
  removeLeftovers: (list: number, items: number[]) => unwrap(commands.removeLeftovers(list, items)),
  undoLeftovers: (list: number) => unwrap(commands.undoLeftovers(list)),
  isAppOpen: (pkg: Package) => unwrap(commands.isAppOpen(pkg)),
  packageDetails: (id: string, source: string) => unwrap(commands.packageDetails(id, source)),
};

export type { Details, Package } from '../bindings';
