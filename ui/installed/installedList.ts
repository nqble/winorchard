/** Which installed apps the Installed tab lists, and in which order. Pure logic, used by `Installed.tsx`. */
import type { Package } from '../bindings';

/** By name; with something typed, only the apps whose name or winget id contains it. */
export function listInstalled(apps: Iterable<Package>, typed: string): Package[] {
  const wanted = typed.trim().toLowerCase();
  const found = [...apps].filter((pkg) => `${pkg.name}\n${pkg.id}`.toLowerCase().includes(wanted));
  return found.sort((a, b) => a.name.localeCompare(b.name));
}
