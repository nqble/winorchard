/**
 * An icon from Windows' own icon font (Segoe Fluent Icons), the set WinUI apps use. Names map to the font's
 * code points, so a component asks for `refresh`, not `\uE72C`. Decorative: the button around it carries the name.
 */
const GLYPHS = {
  search: '\uE721',
  refresh: '\uE72C',
  settings: '\uE713',
  minimize: '\uE921',
  maximize: '\uE922',
  restore: '\uE923',
  close: '\uE8BB',
  waiting: '\uE823',
  check: '\uE73E',
  restart: '\uE777',
  failed: '\uE711',
  notStarted: '\uE738',
  caution: '\uE7BA',
  info: '\uE946',
  package: '\uE7B8',
  store: '\uE719',
  terminal: '\uE756',
  code: '\uE943',
  sync: '\uE895',
  stack: '\uE8F1',
  up: '\uE70E',
  down: '\uE70D',
  right: '\uE76C',
  puzzle: '\uEA86',
};

export type GlyphName = keyof typeof GLYPHS;

export function Glyph({ name, size = 16 }: { name: GlyphName; size?: number }) {
  return (
    <span aria-hidden="true" class="font-icons leading-none" style={{ fontSize: `${size}px` }}>
      {GLYPHS[name]}
    </span>
  );
}
