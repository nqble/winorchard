/** Which installed apps the Installed tab lists, and in which order. Pure logic, used by `Installed.tsx`. */
import type { Package } from '../bindings';

/** By name; with something typed, only the apps whose name or winget id contains it. */
export function listInstalled(apps: Iterable<Package>, typed: string): Package[] {
  const wanted = typed.trim().toLowerCase();
  const found = [...apps].filter((pkg) => `${pkg.name}\n${pkg.id}`.toLowerCase().includes(wanted));
  return found.sort((a, b) => a.name.localeCompare(b.name));
}

/** `MSIX\Name_1.0_x64__publisher` → `msix\name_publisher`: the id of a Store app changes with every version. */
function withoutVersion(id: string): string {
  const parts = id.toLowerCase().split('_');
  const isStoreApp = parts[0].startsWith('msix\\') && parts.length > 2;
  return isStoreApp ? `${parts[0]}_${parts[parts.length - 1]}` : id.toLowerCase();
}

export function isSameApp(id: string, other: string): boolean {
  return withoutVersion(id) === withoutVersion(other);
}

export function findApp(apps: Package[], id: string): Package | null {
  return apps.find((app) => isSameApp(app.id, id)) ?? null;
}
