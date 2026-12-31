/** Bundled UI translations and placeholder formatting. English doubles as the fallback. */
import simplified from './zh-Hans.json' with { type: 'json' };
import traditional from './zh-Hant.json' with { type: 'json' };

/** Script-based tags, matching the system's default Chinese language tags. */
export type Language = 'en' | 'zh-Hans' | 'zh-Hant';

const catalogs: Record<Exclude<Language, 'en'>, Record<string, string>> = {
  'zh-Hans': simplified,
  'zh-Hant': traditional,
};
let language: Language = 'en';

/**
 * The language to use before the person picks one. WebView2's `navigator.language` follows Windows' language list,
 * so the system's default needs no extra command. Region tags without a script (zh-TW, zh-HK, zh-MO) imply Hant.
 */
export function systemLanguage(tag = typeof navigator !== 'undefined' ? navigator.language : undefined): Language {
  const parts = (tag ?? '').toLowerCase().split(/[-_]/);
  if (parts[0] !== 'zh') return 'en';
  return parts.includes('hant') || parts.includes('tw') || parts.includes('hk') || parts.includes('mo')
    ? 'zh-Hant'
    : 'zh-Hans';
}

export function setLanguage(next: Language): void {
  language = next;
}

export function t(english: string, ...values: Array<string | number>): string {
  const catalog = language === 'en' ? undefined : catalogs[language];
  const message = catalog && Object.prototype.hasOwnProperty.call(catalog, english) ? catalog[english] : english;
  return message.replace(/\{(\d+)\}/g, (placeholder, index: string) => {
    const value = values[Number(index)];
    return value === undefined ? placeholder : String(value);
  });
}

// Written by Rust (`blame` and `quote` in src-tauri/src/winget/errors.rs) with names or the installer's words in them.
const IN_USE = /^The installer failed, and this app is in use by (.+)\. Close \1 and try again\.$/;
const IN_USE_TEXT = 'The installer failed, and this app is in use by {0}. Close {0} and try again.';
const INSTALLER_SAYS = /^The installer says: “(.+)”$/;
const INSTALLER_SAYS_TEXT = 'The installer says: “{0}”';

/** Preserve winget’s code, the installer’s exit code and any unrecognized diagnostic text. */
export function diagnosticText(message: string): string {
  const suffix = message.match(/ \(0x[\da-f]+(, exit code \d+)?\)$/i)?.[0];
  const text = suffix ? message.slice(0, -suffix.length) : message;
  return translated(text) + (suffix ?? '');
}

function translated(text: string): string {
  const programs = text.match(IN_USE)?.[1];
  if (programs) return t(IN_USE_TEXT, programs);
  const reason = text.match(INSTALLER_SAYS)?.[1];
  return reason ? t(INSTALLER_SAYS_TEXT, reason) : t(text);
}
