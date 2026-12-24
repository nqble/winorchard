/** A tool's icon on a tile, where an app has its logo: tools have none of their own. */
import { Glyph } from '../components/Glyph';
import { toolIcon } from './tools';

export function ToolIcon({ name, size = 32 }: { name: string; size?: number }) {
  return (
    <span
      class="flex shrink-0 items-center justify-center rounded-control bg-control text-accent"
      style={{ width: `${size}px`, height: `${size}px` }}
    >
      <Glyph name={toolIcon(name)} size={size / 2} />
    </span>
  );
}
