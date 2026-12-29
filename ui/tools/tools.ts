/**
 * What the Tools tab knows about Topgrade's tools: their names, icons and what an update covers, which ones "Update
 * all" leaves out, and how a tool looks to the queue. Pure logic, used by the other files here and the queue's card.
 */
import type { Package, TopgradeStep } from '../bindings';
import type { GlyphName } from '../components/Glyph';
import type { Preferences } from '../settings/preferences';
import { t } from '../i18n/language.ts';

/** A tool that can be updated. */
export type Tool = TopgradeStep & { id: string };
type Choices = Pick<Preferences, 'toolsOff' | 'toolsOn'>;

/** The `source` of a tool in the queue. Must match `SOURCE` in src-tauri/src/topgrade/mod.rs. */
const TOOL_SOURCE = 'topgrade';

/** "Update all" leaves these out until the user includes them: one updates every Store app, one asks for admin rights. */
const START_LEFT_OUT = ['microsoft_store', 'tailscale'];

/** Clearer than Topgrade's own names. */
const NAMES: Record<string, string> = {
  'Update WSL': 'WSL',
  'GitHub CLI Extensions': 'GitHub CLI',
  pip3: 'pip',
  'PowerShell Modules Update': 'PowerShell modules',
};

/** What an update covers, by Topgrade's id. Tools whose name says it all, or without a line here, show none. */
const DESCRIPTIONS: Record<string, () => string> = {
  cargo: () => t('Programs installed with cargo'),
  chocolatey: () => t('Chocolatey packages'),
  containers: () => t('Container images'),
  dotnet: () => t('Global .NET tools'),
  gem: () => t('Ruby gems'),
  github_cli_extensions: () => t('Its extensions'),
  microsoft_store: () => t('All Store apps at once'),
  node: () => t('Global npm packages'),
  pip3: () => t('pip itself, not your packages'),
  pipx: () => t('Programs installed with pipx'),
  pnpm: () => t('Global pnpm packages'),
  rustup: () => t('Rust toolchains'),
  scoop: () => t('Scoop apps'),
  tailscale: () => t('Asks for administrator rights'),
  wsl: () => t('Everything inside your Linux systems'),
  wsl_update: () => t('Windows Subsystem for Linux'),
  yarn: () => t('Global Yarn packages'),
};

const ICONS: Array<[RegExp, GlyphName]> = [
  [/store/i, 'store'],
  [/wsl/i, 'terminal'],
  [/container|docker|podman/i, 'stack'],
  [/extension|plugin|vscode|code/i, 'puzzle'],
  [/rust|cargo|\.net|go\b|gup|git|powershell/i, 'code'],
];

/** Each kind of tool has its own icon, so the list can be scanned; package managers and unknown tools share one. */
export function toolIcon(name: string): GlyphName {
  const match = ICONS.find(([pattern]) => pattern.test(name));
  return match ? match[1] : 'package';
}

/** Sample tools (src-tauri/src/sample.rs) are treated like the tool they play. */
function realId(id: string): string {
  return id.replace(/^sample_/, '');
}

export function toolName(step: TopgradeStep): string {
  return NAMES[step.name] ?? step.name;
}

export function description(id: string): string {
  return DESCRIPTIONS[realId(id)]?.() ?? '';
}

/** A tool as the queue takes it: like an app without versions, because Topgrade doesn't tell them. */
export function toolPackage(tool: Tool): Package {
  return { id: tool.id, name: toolName(tool), source: TOOL_SOURCE, version: '', available: null };
}

export function isTool(pkg: Pick<Package, 'source'>): boolean {
  return pkg.source === TOOL_SOURCE;
}

export function isReady(step: TopgradeStep): step is Tool {
  return step.id !== null && step.status === 'Ready';
}

export function isLeftOut(id: string, { toolsOff, toolsOn }: Choices): boolean {
  if (START_LEFT_OUT.includes(realId(id))) return !toolsOn.includes(id);
  return toolsOff.includes(id);
}

/** The choices after a tool was left out or included again. */
export function withTool(choices: Choices, id: string, include: boolean): Choices {
  const without = (list: string[]) => list.filter((other) => other !== id);
  const { toolsOff, toolsOn } = { toolsOff: without(choices.toolsOff), toolsOn: without(choices.toolsOn) };
  if (START_LEFT_OUT.includes(realId(id))) return { toolsOff, toolsOn: include ? [...toolsOn, id] : toolsOn };
  return { toolsOff: include ? toolsOff : [...toolsOff, id], toolsOn };
}

/** The list's three parts, each in the order Rust gives them. */
export function groupTools(steps: TopgradeStep[], choices: Choices) {
  const ready = steps.filter(isReady);
  return {
    included: ready.filter((tool) => !isLeftOut(tool.id, choices)),
    leftOut: ready.filter((tool) => isLeftOut(tool.id, choices)),
    unavailable: steps.filter((step) => !isReady(step)),
  };
}
