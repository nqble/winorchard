import assert from 'node:assert/strict';
import { test } from 'node:test';
import { claudeCodeCommand, instruction, settingsFile } from '../../ui/settings/aiSetup.ts';

const access = { on: true, program: 'C:\\Users\\Sam Doe\\WinOrchard\\winorchard.exe', argument: '--mcp' };

test('each way to connect an AI app names the program and its argument', () => {
  assert.ok(instruction(access).includes(`- Command: ${access.program}\n- Arguments: --mcp`));
  assert.equal(
    claudeCodeCommand(access),
    'claude mcp add --scope user winorchard "--" "C:\\Users\\Sam Doe\\WinOrchard\\winorchard.exe" --mcp',
  );
  assert.deepEqual(JSON.parse(settingsFile(access)), {
    mcpServers: { winorchard: { command: access.program, args: ['--mcp'] } },
  });
});
