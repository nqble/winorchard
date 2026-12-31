/**
 * What connects an AI app to WinOrchard, ready to paste. In English, like the names in those apps' settings; the
 * question is for a person to read and ask, so it is translated (AiApps.tsx).
 */
import type { AiAccess } from '../bindings';

const NAME = 'winorchard';

/** For an AI app that can change its own settings. */
export function instruction({ program, argument }: AiAccess): string {
  return [
    'Connect yourself to WinOrchard, the app updater on this PC.',
    'Add this local (stdio) MCP server to your user settings and keep the servers that are already there:',
    `- Name: ${NAME}`,
    `- Command: ${program}`,
    `- Arguments: ${argument}`,
    'It can only read. Then tell me whether I have to restart you.',
  ].join('\n');
}

/** The quotes around -- keep PowerShell from swallowing it. */
export function claudeCodeCommand({ program, argument }: AiAccess): string {
  return `claude mcp add --scope user ${NAME} "--" "${program}" ${argument}`;
}

export function settingsFile({ program, argument }: AiAccess): string {
  return JSON.stringify({ mcpServers: { [NAME]: { command: program, args: [argument] } } }, null, 2);
}
