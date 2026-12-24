/** Which tools can be updated, which ones "Update all" leaves out, and how they look. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { groupTools, isTool, toolIcon, toolName, toolPackage, withTool } from '../../ui/tools/tools.ts';

const step = (id: string | null, status = 'Ready', name = id ?? 'Unknown') => ({ id, name, status });
const NONE = { toolsOff: [], toolsOn: [] };

test('kinds of tools get their own icons', () => {
  assert.equal(toolIcon('Microsoft Store'), 'store');
  assert.equal(toolIcon('Update WSL'), 'terminal');
  assert.equal(toolIcon('Containers'), 'stack');
  assert.equal(toolIcon('GitHub CLI Extensions'), 'puzzle');
  assert.equal(toolIcon('rustup'), 'code');
  assert.equal(toolIcon('.NET'), 'code');
});

test('package managers and unknown tools get the package icon', () => {
  assert.equal(toolIcon('Scoop'), 'package');
  assert.equal(toolIcon('npm'), 'package');
  assert.equal(toolIcon('Something new'), 'package');
});

test('only ready tools can be updated', () => {
  const steps = [step('scoop'), step('containers', 'Check failed'), step('wsl', 'Needs a terminal'), step(null)];
  const { included, leftOut, unavailable } = groupTools(steps, NONE);
  assert.deepEqual(
    included.map((tool) => tool.id),
    ['scoop'],
  );
  assert.equal(leftOut.length, 0);
  assert.equal(unavailable.length, 3);
});

test('the Store and Tailscale are left out until the user includes them', () => {
  const steps = [step('scoop'), step('microsoft_store'), step('tailscale')];
  const leftOut = (choices: Parameters<typeof groupTools>[1]) =>
    groupTools(steps, choices).leftOut.map((tool) => tool.id);
  assert.deepEqual(leftOut(NONE), ['microsoft_store', 'tailscale']);
  const withStore = withTool(NONE, 'microsoft_store', true);
  assert.deepEqual(leftOut(withStore), ['tailscale']);
  const withoutScoop = withTool(withStore, 'scoop', false);
  assert.deepEqual(leftOut(withoutScoop), ['scoop', 'tailscale']);
  assert.deepEqual(withTool(withTool(withoutScoop, 'scoop', true), 'microsoft_store', false), NONE);
});

test('the queue tells a tool from an app', () => {
  const tool = toolPackage({ id: 'wsl_update', name: 'Update WSL', status: 'Ready' });
  assert.equal(tool.name, 'WSL');
  assert.equal(isTool(tool), true);
  assert.equal(isTool({ source: 'winget' }), false);
  assert.equal(toolName(step('scoop', 'Ready', 'Scoop')), 'Scoop');
});
