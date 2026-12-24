/**
 * How a Topgrade step looks and starts out on the System tab. Each kind of tool gets its own icon so the list can be
 * scanned (package managers, developer tools, Windows parts), and only steps Topgrade reports as "Ready" start
 * switched on: a tool whose check failed, or that needs a terminal, would only fail when run. Step names come from
 * Topgrade (see `src-tauri/src/topgrade/`).
 */
import type { GlyphName } from '../components/Glyph';

/** The status Topgrade's dry run gives a step that can run now. */
export const READY = 'Ready';

const ICONS: Array<[RegExp, GlyphName]> = [
  [/store/i, 'store'],
  [/windows update/i, 'sync'],
  [/wsl/i, 'terminal'],
  [/container|docker|podman/i, 'stack'],
  [/extension|plugin|vscode|code/i, 'puzzle'],
  [/rust|cargo|\.net|go\b|gup|git|powershell/i, 'code'],
];

/** The icon for a step by its name; package managers and anything unknown get the package icon. */
export function stepIcon(name: string): GlyphName {
  const match = ICONS.find(([pattern]) => pattern.test(name));
  return match ? match[1] : 'package';
}

export function isReady(status: string): boolean {
  return status === READY;
}

/** The switched off tools after one switch was pressed. */
export function toggled(toolsOff: string[], id: string): string[] {
  return toolsOff.includes(id) ? toolsOff.filter((other) => other !== id) : [...toolsOff, id];
}
