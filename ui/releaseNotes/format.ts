/**
 * The release notes format (docs/RELEASING.md, "Release notes"), read here for the window and checked here for the
 * release: tools/release-notes.mjs refuses an entry of docs/CHANGELOG.md that breaks it. Pure logic.
 */

import type { Language } from '../i18n/language';

export type SectionKind = 'new' | 'improved' | 'fixed' | 'performance' | 'hood';

/** Every section a release may have, in the order they must appear. A new one also needs a color in ReleaseNotes.tsx. */
export const NOTE_SECTIONS: {
  kind: SectionKind;
  icon: string;
  name: string;
  simplified: string;
  traditional: string;
}[] = [
  { kind: 'new', icon: '✨', name: 'New', simplified: '新增', traditional: '新增' },
  { kind: 'improved', icon: '🛠', name: 'Improved', simplified: '改进', traditional: '改進' },
  { kind: 'fixed', icon: '🐛', name: 'Fixed', simplified: '修复', traditional: '修復' },
  { kind: 'performance', icon: '⚡', name: 'Performance', simplified: '性能', traditional: '效能' },
  { kind: 'hood', icon: '🧰', name: 'Under the hood', simplified: '内部改动', traditional: '內部改動' },
];

/** What follows this line on GitHub (which file to download) is of no use to someone who already has the app. */
export const END_OF_NOTES = '---';

export type NoteSection = { kind: SectionKind; icon: string; name: string; note: string; items: string[] };
export type Notes = { title: string; intro: string[]; sections: NoteSection[] };

/** A piece of a line: plain, bold, code, or a link. */
export type Piece = { text: string; style?: 'bold' | 'code'; url?: string };

const HEADING = /^#{1,6}\s+(.*)$/;
const TITLE = /^\*\*([^*]+)\*\*$/;
const ITEM = /^[-*]\s+(.*)$/;
/** Emoji may carry an invisible "show in color" mark (U+FE0F) or not; both mean the same icon. */
const COLOR_MARK = /\uFE0F/g;

/** "⚡ Performance — v1.1.0 vs v1.0.0" is Performance: what follows " — " is a free note. */
function sectionOf(heading: string) {
  const [name, note = ''] = heading.replace(COLOR_MARK, '').split(' — ');
  const section = NOTE_SECTIONS.find(({ icon, name: english, simplified, traditional }) =>
    [`${icon} ${english}`, `${icon} ${simplified}`, `${icon} ${traditional}`].includes(name.trim()),
  );
  return section && { ...section, note: note.trim() };
}

function linesOf(text: string): string[] {
  return text
    .replace(/\r/g, '')
    .split('\n')
    .map((line) => line.trim());
}

/** Stands before a translation in a release's text; GitHub doesn't show it. */
export function translationMark(language: Language): string {
  return `<!-- notes:${language} -->`;
}

const ANY_MARK = /<!-- notes:[^ ]+ -->/;
const END_OF_TRANSLATION = /<!-- notes:|<\/details>/;

/** The part of a release's text in this language, or the English one when there is no translation. */
function inLanguage(body: string, language: Language): string {
  const mark = translationMark(language);
  const start = body.indexOf(mark);
  if (start < 0) return body.split(ANY_MARK)[0];
  const rest = body.slice(start + mark.length);
  const end = rest.search(END_OF_TRANSLATION);
  return end < 0 ? rest : rest.slice(0, end);
}

/** Reads a release's text from GitHub. Sections it doesn't know are left out. */
export function parseNotes(release: string, language: Language = 'en'): Notes {
  const body = inLanguage(release, language);
  const notes: Notes = { title: '', intro: [], sections: [] };
  let section: NoteSection | null = null;
  let known = true;
  for (const line of linesOf(body)) {
    if (line === END_OF_NOTES) break;
    if (!line) continue;
    const heading = HEADING.exec(line)?.[1];
    if (heading) {
      const found = sectionOf(heading);
      known = found !== undefined;
      section = found ? { ...found, items: [] } : null;
      if (section) notes.sections.push(section);
      continue;
    }
    const item = ITEM.exec(line)?.[1];
    const title = TITLE.exec(line)?.[1];
    if (section && item) section.items.push(item);
    else if (!section && known && title && !notes.title) notes.title = title;
    else if (!section && known) notes.intro.push(item ?? line);
  }
  return notes;
}

/** What is wrong with one changelog entry (empty: nothing). */
export function noteProblems(entry: string): string[] {
  const problems: string[] = [];
  let last = -1;
  for (const line of linesOf(entry)) {
    const heading = HEADING.exec(line)?.[1];
    if (!heading) continue;
    const section = sectionOf(heading);
    if (!section) {
      problems.push(`unknown section "${heading}"`);
      continue;
    }
    if (!/^###\s/.test(line)) problems.push(`write "${heading}" as ### ${heading}`);
    const index = NOTE_SECTIONS.findIndex(({ kind }) => kind === section.kind);
    if (index === last) problems.push(`"${section.name}" appears twice`);
    if (index < last) problems.push(`"${section.name}" must come before "${NOTE_SECTIONS[last].name}"`);
    last = Math.max(last, index);
  }
  if (last === -1) problems.push('it has no sections');
  return problems;
}

/** What a translated entry lacks: it must have the same sections as the English one, with as many items in each. */
export function translationProblems(english: string, translated: string): string[] {
  const shape = (entry: string) => parseNotes(entry).sections.map(({ name, items }) => `${name}: ${items.length}`);
  const wanted = shape(english).join(', ');
  const found = shape(translated).join(', ');
  return wanted === found ? [] : [`the translation has other items (${found}) than the English entry (${wanted})`];
}

/** Splits a line at its **bold**, `code` and [links](https://…). Anything else stays as written. */
export function pieces(line: string): Piece[] {
  const marked = /\*\*([^*]+)\*\*|`([^`]+)`|\[([^\]]+)\]\((https:\/\/[^)\s]+)\)/g;
  const found: Piece[] = [];
  let end = 0;
  for (const match of line.matchAll(marked)) {
    if (match.index > end) found.push({ text: line.slice(end, match.index) });
    if (match[1]) found.push({ text: match[1], style: 'bold' });
    else if (match[2]) found.push({ text: match[2], style: 'code' });
    else found.push({ text: match[3], url: match[4] });
    end = match.index + match[0].length;
  }
  if (end < line.length) found.push({ text: line.slice(end) });
  return found;
}
