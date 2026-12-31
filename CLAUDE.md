# WinOrchard: how we build it

Read this before changing anything. It is the standing brief for every session and contributor, human or Claude.
When this file and your habits disagree, this file wins. When this file is unclear, ask before guessing.

**Where to look:** `docs/ARCHITECTURE.md` (map of every file), `docs/decisions/` (choices already made).

## Commands

- Run the app: `npm run dev` (Tauri window with live reload of the screens).
- Before every commit: `npm test` (Rust tests and the UI tests in `tests/ui/`), `npm run check:format`, `npm run check:types`, and
  `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets` with zero warnings. Fix formatting with
  `npm run format`.
- One Rust test: `cargo test --manifest-path src-tauri/Cargo.toml <name filter>`. One UI test file:
  `node --test tests/ui/<name>.test.ts` (pure logic only; Node runs TypeScript directly).

## The big picture

A Rust process (`src-tauri/`) does all the work with the system: it runs winget through its PowerShell module
(`winget/`, via `powershell.rs`) and answers the window through Tauri commands (`src-tauri/src/commands/`). The
window (`ui/`) is Preact with TypeScript and Tailwind, built by Vite. It calls the commands through `ui/bindings.ts`,
which tauri-specta generates from the Rust code, and keeps its data with TanStack Query (`ui/api/`).

## 1. Principles, in priority order

When two principles conflict, the higher one wins.

1. **Safe with the user's PC.** WinOrchard installs software, sometimes as administrator. It only ever runs winget
   with ids it showed the user, passes anything typed as environment variables (never inside script text), and never
   changes Windows or firewall settings. Anything that runs elevated accepts only an explicit list of ids. The one
   thing it removes by itself is what the person ticked of an uninstalled app's leftovers, and only what Undo can put
   back (`leftovers/remove.rs`).
2. **Readable by a newcomer.** Write for a developer who knows TypeScript or Rust but has never seen this project:
   they should understand a file by reading it top to bottom. Prefer obvious code over clever code.
3. **Fast and light.** About 0% CPU when idle (no timers or polling outside a running batch); winget calls run off
   the main thread; the list shows the cached results at once and refreshes behind them. Measure memory and startup
   before and after a change that could cost either. The window behaves like an app, not a web page
   (`ui/shell/noBrowser.ts`).
4. **Simple to extend.** Adding a tab, setting or command touches as few places as possible, and
   `docs/ARCHITECTURE.md` says where.

## 2. Code shape

- **Formatting is automatic:** Prettier (120 columns, single quotes) and rustfmt (120 columns). Run `npm run format`.
- **One statement per line.** No long `.map().filter().map()` chains: name the steps.
- **Short functions.** Aim for under ~40 lines. If a function needs a comment to separate its parts, split it.
- **Return early** instead of nesting `if`s more than two levels deep.
- **Descriptive names.** `selectedPackage`, not `sel`. Single letters only in tiny lambdas.
- **No magic numbers.** Name them as constants and say where else they must match.
- **No dead code, no commented-out code, no duplicate helpers.** Search for an existing helper before writing one.
- **User-facing text** goes in the file's `TEXT` block, not inline in the markup. Plain, friendly English.

## 3. Comments and docs

- **Explain why, not what.** The code says what it does; the comment says why it has to be this way.
- **Each file starts with a short header:** what the file is for, and where to look for related code.
- **Keep comments and docs true.** If a change makes a comment or doc wrong, fix it in the same commit.
- **Everything in the repository is written for everyone** (users and contributors), never as notes to one person.
  Reference docs go in `docs/`, choices already made in `docs/decisions/`. No new markdown files elsewhere.
- **Every release has its own release notes**, in the format of `docs/RELEASING.md`. A change users notice adds its line
  to the coming version's entry in `docs/CHANGELOG.md` and its translations in `CHANGELOG.zh-Hans.md` and
  `CHANGELOG.zh-Hant.md`, in the same commit.
- **New Chinese text** comes from [Index-Translate](https://index-translate.bilibili.com), then its mistakes are
  corrected by hand. A text a contributor translated stays as they wrote it.

## 4. Structure

- Follow the map in `docs/ARCHITECTURE.md`. A new feature gets its own Rust module and its own folder in `ui/`; don't
  grow a file past ~400 lines.
- **Rust:** `main.rs` only wires things together. Commands the window calls live in `commands/`, one file per topic,
  registered in `commands/mod.rs`. The work itself lives in its own module (`winget/`, …), not in the command.
- **Window:** screens call the Rust side only through the hooks in `ui/api/queries.ts`. Never edit `ui/bindings.ts`:
  a development build rewrites it from the Rust code.
- **Dependencies:** ask first, and say why in the commit message.
- **Windows-only for now.** Code that only makes sense on Windows says so in its header.

## 5. UI rules

Firm: **anything clickable works with the keyboard and has a name** a screen reader can say (a real `<button>`, a
linked label, or `aria-label`). Also:

- **Use the design tokens** (`@theme` in `ui/styles/app.css`) through Tailwind classes. No raw colors or sizes in
  components.
- **Use the shared building blocks** in `ui/components/` instead of one-off controls. A new screen should look like it
  was always part of the app.
- **No redundant words.** Every text the app shows (labels, descriptions, messages, tooltips, in every language) says
  something its title, control or surroundings don't already say; a setting that explains itself has no description. Use
  the shortest plain wording that keeps the meaning, the same words for the same thing, and an existing text before a new
  one. Keep what people need to decide or recover: what happens, why it failed, what to do next. Check this on every
  text you add or change.
- The app should feel at home on Windows 11: its spacing, fonts, accent color and control shapes.

## 6. Tests

- **Every bug fix comes with a test** that fails without the fix. Every feature comes with tests for it.
- If a test fails, stop and report it. Never delete or weaken a test to make it pass.

## 7. Commits

- **Small, focused commits**, in [Conventional Commits](https://www.conventionalcommits.org) form:
  `type(scope): summary`, lower case, no full stop, under ~72 characters. Types: `feat`, `fix`, `perf`, `refactor`,
  `test`, `docs`, `style`, `build`, `ci`, `chore`.
- **No AI co-author or "Generated with" lines** in commits, pull requests or code.
