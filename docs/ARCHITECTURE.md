# Architecture

How WinOrchard fits together, and where every file lives. Keep this map true: a change that adds, moves or removes a
file updates it in the same commit.

## The two halves

```
 window (ui/, Preact + TypeScript)            Rust process (src-tauri/)
 ┌───────────────────────────────┐   Tauri   ┌─────────────────────────────┐
 │ screens → api/queries.ts      │ commands  │ commands/ → winget/          │
 │   (TanStack Query)            │ ────────► │   → powershell.rs            │
 │ api/client.ts → bindings.ts   │ ◄──────── │       → pwsh + Microsoft.    │
 └───────────────────────────────┘  results  │         WinGet.Client        │
                                             └─────────────────────────────┘
```

The window never touches the system (its only own network request fetches release notes from GitHub). It asks the Rust side through commands, whose TypeScript types tauri-specta
generates into `ui/bindings.ts` each time a development build starts.

## Rust: `src-tauri/src/`

| File                         | What it does                                                                                                                        |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `main.rs`                    | Entry point: registers commands, writes `ui/bindings.ts` in development builds, starts the window.                                  |
| `single_instance.rs`         | Lets the app open only once: a second start opens or shows the first one's window.                                                  |
| `background.rs`              | Keeps the app in the notification area when its window closes: the icon, freeing the window, Quit.                                  |
| `app_info.rs`                | The app's name, version and data folder (`%LOCALAPPDATA%\WinOrchard`), and saving a list there whole.                               |
| `debug.rs`                   | The log (`<data folder>\logs\app.log`): what ran, how long it took, how it ended, and where it crashed.                             |
| `problem_report.rs`          | The text of "Report a problem": versions and the log's newest problems, with names hidden.                                          |
| `powershell.rs`              | Runs a PowerShell script with no console window; hands it the bundled winget module; user input in environment variables.           |
| `commands/mod.rs`            | The list of commands the window may call.                                                                                           |
| `commands/packages.rs`       | Updates, search, update and install, each on a worker thread.                                                                       |
| `winget/mod.rs`              | The winget scripts and their parsing: `list_updates`, `search`, `run_action`.                                                       |
| `winget/rank.rs`             | Orders search results so the app a person meant comes first.                                                                        |
| `winget/errors.rs`           | winget's status names and error codes in plain words.                                                                               |
| `winget/installer_log.rs`    | The lines of an installer's own log that say why it failed.                                                                         |
| `winget/installer_reason.rs` | Why an installer failed, in its own words, from Windows' event log.                                                                 |
| `winget/parts.rs`            | Leaves out what only belongs to other apps, such as Store frameworks.                                                               |
| `winget/cache.rs`            | Saved lists: the last updates (shown at once at startup) and every installed app (for Installed and Discover).                      |
| `winget/last_check.rs`       | Whether the last check was minutes ago, so a window that opens again can skip it.                                                   |
| `queue/mod.rs`               | Updates, installs and uninstalls, tools included, one at a time on its own thread; sends the queue to the window after each change. |
| `queue/admin.rs`             | When the queue asks Windows for administrator rights.                                                                               |
| `queue/order.rs`             | Runtimes and PowerShell go last, because their installers close other programs.                                                     |
| `queue/pending.rs`           | The updates a cut-off queue didn't get to, so the window can offer to carry on.                                                     |
| `queue/failures.rs`          | The newest failures, kept in `failures.json` until the app updates, for `mcp/`.                                                     |
| `mcp/mod.rs`                 | What AI apps may read: the switch, and the server an AI app starts with `--mcp`.                                                    |
| `mcp/protocol.rs`            | The protocol's messages (MCP), for older and newer AI apps.                                                                         |
| `mcp/tools.rs`               | What an AI app can ask, and the answers, with names hidden.                                                                         |
| `elevated.rs`                | One administrator prompt for several apps: a helper that only updates the ids it was started with.                                  |
| `pipe.rs`                    | The private line WinOrchard and that helper talk over.                                                                              |
| `shortcuts.rs`               | Removes desktop shortcuts and Start menu entries that installs, and updates on the desktop, add.                                    |
| `installer/hooks.nsh`        | (`src-tauri/installer/`) WinOrchard's own installer: the shortcut choices on its last page.                                         |
| `per_user.rs`                | Apps installed for this account only, which skip the administrator helper.                                                          |
| `in_use.rs`                  | Which open programs use an app's files: asked after a failed update and before an uninstall.                                        |
| `uninstall/mod.rs`           | One uninstall: runs winget, then checks that the app is gone; which apps it is not offered for.                                     |
| `uninstall/entries.rs`       | Windows' list of installed programs: how each is uninstalled, its folder and its account.                                           |
| `uninstall/outcome.rs`       | What an uninstaller's exit code means, and its messages.                                                                            |
| `uninstall/store.rs`         | Whether a Store package is really gone, asked of Windows: winget's list can stay behind.                                            |
| `leftovers/mod.rs`           | What an uninstalled app left behind: looks before and after the uninstall.                                                          |
| `leftovers/find.rs`          | Where it looks and what counts as evidence.                                                                                         |
| `leftovers/names.rs`         | Compares app and publisher names with folder and key names, always whole.                                                           |
| `leftovers/guard.rs`         | What is never shown or removed, whatever the evidence. Every folder goes through it.                                                |
| `leftovers/folders.rs`       | What Windows says about a folder: its own ones, synced ones, links, and whether this account may delete it.                         |
| `leftovers/pointers.*`       | Shortcuts, startup entries, App Paths and tasks of this account, with the program each opens.                                       |
| `leftovers/lists.rs`         | The lists found, kept in `leftovers.json` until the person has dealt with them.                                                     |
| `leftovers/remove.rs`        | Removes what the person ticked: looks at it again, saves the way back, then removes it.                                             |
| `leftovers/undo.rs`          | Puts it back from the journal, and never replaces what is there now.                                                                |
| `leftovers/journal.rs`       | What was removed and how to put it back, written before each step (`removed`; 30 days, or until its page is closed).                |
| `leftovers/recycle_bin.rs`   | To the Recycle Bin and back; stops Windows from deleting for good.                                                                  |
| `leftovers/registry.rs`      | Saves, deletes and restores registry keys and startup entries.                                                                      |
| `leftovers/tasks.*`          | The same for a scheduled task.                                                                                                      |
| `leftovers/samples.rs`       | Made-up leftovers for sample mode.                                                                                                  |
| `icon_cache.rs`              | Keeps found icons on disk, and says when one is looked up again.                                                                    |
| `icons.rs`, `icons.ps1`      | App icons for the lists, from uninstall entries, the Start menu and Store packages.                                                 |
| `sample.rs`                  | Sample mode (Settings > Developer): made-up apps and tools, pretend actions, to try screens safely.                                 |
| `shown.rs`                   | The apps shown in this session: the queue takes no other.                                                                           |
| `topgrade/mod.rs`            | The Tools tab's work: find Topgrade, look for tools with four dry runs at once, preview or run only those.                          |
| `topgrade/logs.rs`           | Updates a tool for the queue, keeps its log, sends the log to the window as it grows, and can end the tool.                         |
| `topgrade/process.rs`        | Runs a program, hands over its output as it comes, and can end it with everything it started.                                       |
| `topgrade/log.rs`            | Turns that output into lines: no color codes, a progress bar stays on its line.                                                     |
| `topgrade/steps.rs`          | Reads Topgrade's help and dry-run summary into steps and their state.                                                               |
| `topgrade/words.rs`          | Topgrade's words for OK, failed and skipped in each language it prints in.                                                          |
| `commands/ai_access.rs`      | Settings > AI apps: the switch, and the program an AI app starts.                                                                   |
| `commands/app.rs`            | Opens the data folder, logs the window's problems, writes the problem report.                                                       |
| `commands/icons.rs`          | App icons for the lists, on a worker thread.                                                                                        |
| `commands/developer.rs`      | Settings > Developer (shown by "Developer mode"): sample mode, the log, caches, the admin prompt.                                   |
| `commands/tools.rs`          | The Tools tab: is Topgrade there, its tools, what one runs, its log, and stopping it.                                               |
| `commands/queue.rs`          | Add to the queue, remove, stop, clear; find updates that were cut off.                                                              |
| `commands/uninstall.rs`      | What to know before an uninstall, and what stayed after it; opens Windows Settings for the rest.                                    |
| `commands/background.rs`     | What the window reports about its work, the icon menu's language, and Quit.                                                         |
| `winget/details.rs`          | Publisher, links and description from `winget show`.                                                                                |

### What runs as administrator

Two PowerShell scripts, both in `elevated.rs`, and only after Windows' own prompt: updating the apps named when the helper
started (with a second PowerShell that only deletes the helper's copy of winget's module afterwards), and moving new
shortcuts from the two folders all accounts share to the Recycle Bin. Both take their data as base64, never as
code, and check it again inside the script. They start a PowerShell that only administrators can replace. The helper
can't be asked for anything but an id from its list, and ends with WinOrchard.

The window loads only its own files: the content policy in `tauri.conf.json` allows no other scripts, and no connections
except to Rust and GitHub's release notes. A new outside address has to be added there.

WinOrchard is installed for one account, so this can't protect against a program that already runs as that account.

`resources/winget/` holds the x64 `Microsoft.WinGet.Client` PowerShell module shipped with the app. Tauri copies it
next to the executable as `winget/`; `powershell.rs` hands that folder to the scripts, which put it at the front of
`PSModulePath` before importing the module. The administrator helper in `elevated.rs` doesn't trust that folder,
which any program of the account can change: it copies the module into `Program Files\WinOrchard helper`, in a
folder only administrators can open, checks there who signed each file, loads the copy, and deletes it when it ends.
A refused file is named in the log.

## Window: `ui/`

| File                     | What it does                                                                                                                                                                                                                                                                                                                     |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `main.tsx`               | Starts the window inside TanStack Query's provider.                                                                                                                                                                                                                                                                              |
| `App.tsx`                | The layout: title bar, tabs and list on the left, selected app on the right.                                                                                                                                                                                                                                                     |
| `queue/`                 | `useQueue` (the queue as Rust sends it), `queueState` (what it means), `actionTexts` (what it says about each action), `QueueCard` (bottom right corner) and its `QueueList`, `QueueAction` (an app's main button and result), `ShortcutQuestion` (asked before an install).                                                     |
| `shell/noBrowser.ts`     | Switches off the web view's browser behavior: right-click menu, reload, print, find, zoom.                                                                                                                                                                                                                                       |
| `shell/`                 | The window's frame: `TitleBar` (own caption buttons, settings gear, `UpdateButton`), `TabStrip`, `QuitPrompt`.                                                                                                                                                                                                                   |
| `shell/useBackground.ts` | Tells Rust whether the window may be freed when it closes (did the work leave something to read?), and handles Quit.                                                                                                                                                                                                             |
| `shell/windowErrors.ts`  | Writes errors in the window's code to the log, each in one line (`describeError.ts`).                                                                                                                                                                                                                                            |
| `bindings.ts`            | Generated from the Rust commands. Never edit by hand.                                                                                                                                                                                                                                                                            |
| `api/client.ts`          | Turns command results into values or thrown errors.                                                                                                                                                                                                                                                                              |
| `api/queries.ts`         | One hook per kind of data (`useUpdates`, `useUpdatePackage`, …). Screens use only these.                                                                                                                                                                                                                                         |
| `components/`            | Shared blocks: `Button`, `Switch`, `Busy`, `AppIcon`, `AppHeader` (top of an app's page), `AppRow` (an app in a list), `Glyph` (Segoe Fluent Icons), `GitHubMark`, `InfoBar`, `focus.ts` (where the keyboard goes when a pressed button disappears).                                                                             |
| `motion/`                | `useListMotion`: list rows glide when one leaves or arrives (`rowShifts.ts` does the sums).                                                                                                                                                                                                                                      |
| `settings/`              | Appearance, update preferences, and `useAppUpdate`: WinOrchard's own one-click updates (`downloadSize.ts`: how much has arrived). `ProjectCard` is the top of the page, `Card` its blocks, `ProblemReport` the text for a GitHub issue, `AiApps` what lets an AI app read WinOrchard (`aiSetup.ts`: the texts that connect one). |
| `releaseNotes/`          | "What's new": when it opens (`useReleaseNotes`), which version was seen last (`seen.ts`), the format (`format.ts`, also used by `tools/release-notes.mjs`), the dialog and its keys (`scrollKeys.ts`).                                                                                                                           |
| `project.ts`             | The GitHub address, for links and release notes.                                                                                                                                                                                                                                                                                 |
| `api/queryDefaults.ts`   | How TanStack Query treats those questions: no refresh by itself, and no waiting for a connection.                                                                                                                                                                                                                                |
| `api/releaseNotes.ts`    | Fetches a version's notes from its GitHub release.                                                                                                                                                                                                                                                                               |
| `tools/`                 | The Tools tab (Topgrade): `useTools` (what it shares), `ToolList`, `ToolDetail`, `ToolLog`; `tools.ts`: each tool's icon and description, and which ones "Update all" leaves out; `logParts.ts`: the live log; `lastTools.ts`: the last list.                                                                                    |
| `installed/`             | The Installed tab: `Installed` (every app on the PC, with a box to find one), `installedList.ts` (which, in what order), `InstalledAction` (Update, Uninstall, or why not), `UninstallQuestion` (asked first).                                                                                                                   |
| `leftovers/`             | What uninstalled apps left behind: `Leftovers` (the group on top of the Installed tab, and an app's page with the tick boxes, Remove and Undo), `leftoverState.ts` (groups, texts, what is ticked at first).                                                                                                                     |
| `discover/`              | The Discover tab: search, install, and Installed / Update for apps already on the PC.                                                                                                                                                                                                                                            |
| `i18n/`                  | `t()` and the Chinese catalogs (`zh-Hans.json`, `zh-Hant.json`); English is the fallback.                                                                                                                                                                                                                                        |
| `updates/`               | The Updates tab: `UpdateList`, `UpdateDetail`, `SelectionView` (several apps selected), `selection.ts` (click, Ctrl, Shift), `versions.ts`.                                                                                                                                                                                      |
| `styles/app.css`         | Design tokens (`@theme`) and base styles.                                                                                                                                                                                                                                                                                        |
| `styles/motion.css`      | Animation lengths and the `motion-…` classes; off when Windows' animation effects are off.                                                                                                                                                                                                                                       |

## Adding things

- **A command:** a function in the right `commands/` file with `#[tauri::command]` and `#[specta::specta]`, listed in
  `commands/mod.rs`; its work in its own module. Run the app once to regenerate `ui/bindings.ts`, then add it to
  `api/client.ts` and a hook in `api/queries.ts`.
- **A tab:** a folder in `ui/` with its list and detail components, and a place in `App.tsx`.
- **An animation:** a `motion-…` class in `styles/motion.css`, timed with its `--motion-…` lengths.
- **A change to the logo:** edit `docs/images/logo.svg` and `logo-small.svg` (40 pixels and less, also in the title bar), then
  run `node tools/app-icons.mjs` to make the icon files in `src-tauri/icons/`.
- **A color or size:** a token in `styles/app.css`, used through its Tailwind class.
