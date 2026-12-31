<p align="center">
  <img src="docs/images/logo.svg" alt="" width="96" height="96">
</p>

<h1 align="center">WinOrchard</h1>

<p align="center">
  <b>All your Windows apps, kept up to date.</b> A light, native-feeling window for winget.
</p>

<p align="center">
  <a href="https://github.com/nqble/winorchard/releases"><img src="https://img.shields.io/github/v/release/nqble/winorchard?style=flat-square" alt="Latest release"></a>
  <a href="https://github.com/nqble/winorchard/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/nqble/winorchard/ci.yml?branch=main&label=checks&style=flat-square" alt="Checks on the main branch"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-blue?style=flat-square" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/nqble/winorchard?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://github.com/nqble/winorchard/releases/latest"><b>Download</b></a> ·
  <a href="docs/CHANGELOG.md">What's new</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#contributing">Contribute</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/updates-dark.png">
    <img src="docs/images/updates-light.png" alt="The Updates tab: apps with updates on the left; the selected app's versions, Update button and details on the right" width="860">
  </picture>
  <br>
  <sub>Pictures use example data.</sub>
</p>

## Why WinOrchard

- 🍎 **Everything in one place.** Update, find, install and uninstall apps without typing a command.
- 🛡️ **One administrator prompt.** Update many apps and Windows asks once, not for each.
- 🪶 **Light.** The installer is about 7 MB. The app uses about 0% CPU when idle and gives its window's memory back.
- 🪟 **At home on Windows 11.** Mica, Windows' own fonts and controls, light and dark.
- 🔒 **Careful by design.** It only installs what you picked, and never changes Windows or firewall settings.

Inspired by [Pearcleaner](https://github.com/alienator88/Pearcleaner), the open-source Mac app cleaner.

## Features

### Updates

See every app with a newer version, then update one, a few (Ctrl or Shift-click) or all of them. Skip a version, or hide
an app that updates itself. When an update fails, WinOrchard says why in plain words. To dig deeper, let an AI app you
already use read the failure: **Settings > AI apps** connects any that supports MCP. It is off by default and can't change
anything.

### Queue

Updates, installs and uninstalls run one after another, with their progress in the corner. Add more at any time, remove waiting
ones and retry failed ones. Close the window and they carry on in the notification area.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/queue-dark.png">
  <img src="docs/images/queue-light.png" alt="The queue in the corner: one app updating, two waiting, two done">
</picture>

### Installed

See every app on your PC, also those that didn't come from winget, and uninstall the ones you no longer need. WinOrchard
asks first, says if the app is open or others may need it, and checks afterwards that it is really gone. Then it shows what
the app left behind: tick what should go, and Undo puts it back.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/installed-dark.png">
  <img src="docs/images/installed-light.png" alt="The Installed tab: every app on the left; the selected one asks whether to uninstall it">
</picture>

### Discover

Search the winget catalog and install with one click. Apps you already have say so, and offer newer versions.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/discover-dark.png">
  <img src="docs/images/discover-light.png" alt="The Discover tab: search results, with an installed app offering a newer version">
</picture>

### Tools

Update your other tools (Scoop, npm, pip, Rust, .NET, WSL and more) through
[Topgrade](https://github.com/topgrade-rs/topgrade), which WinOrchard can install for you. They go through the same queue
as your apps. See what each tool runs before it runs, watch its output while it does, and leave out tools you'd rather
update yourself.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/tools-dark.png">
  <img src="docs/images/tools-light.png" alt="The Tools tab: the tools found, those left out in one line below them, and the commands the selected one runs">
</picture>

### Settings

Choose how updates are checked, whether new apps may add desktop shortcuts and Start menu entries, and a light or dark
theme.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
  <img src="docs/images/settings-light.png" alt="Settings: switches for updates and for the shortcuts of new apps">
</picture>

### Languages

English, Simplified Chinese and Traditional Chinese.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/chinese-dark.png">
  <img src="docs/images/chinese-light.png" alt="The Updates tab in Simplified Chinese">
</picture>

## Get started

1. **Download** the installer from the [latest release](https://github.com/nqble/winorchard/releases/latest) and run it. It isn't
   code-signed yet: if SmartScreen warns, click **More info → Run anyway**.
2. **Open WinOrchard.** It lists the apps with updates.
3. **Pick an app and press Update**, or press **Update all**.

You need Windows 10 or 11 (x64) with winget, which Windows includes as **App Installer**. WinOrchard ships the
`Microsoft.WinGet.Client` PowerShell module it uses, so no PowerShell module has to be installed by hand.

WinOrchard updates itself in one click. A preview version (0.1.0) doesn't: download the latest release once.

**Is it safe?** It's open source, and official downloads come only from the Releases page.

- It only runs winget with apps it showed you. What you type is passed on as data, never as a script.
- After an uninstall it removes only what you tick, and nothing that couldn't be put back. Files go to the Recycle Bin.
- Its administrator helper only updates the apps you chose, then closes. If you turn shortcuts off, a second prompt only
  moves new shortcuts in the folders all accounts share to the Recycle Bin.
- It never runs Windows Update through Topgrade.

SmartScreen's warning only means the download isn't signed. An **antivirus detection** is different: don't override it;
[open an issue](https://github.com/nqble/winorchard/issues) with the detection's name.

## Privacy

- No account, no analytics, no telemetry. WinOrchard keeps your list of apps on your PC.
- WinOrchard itself contacts only **GitHub, for its own updates and release notes**. The automatic check can be turned off.
- If you let an AI app read WinOrchard, what it reads usually goes to that app's provider. Your account's and PC's names and
  logins in web addresses are hidden.
- winget, Topgrade and Windows' web view make their own connections, such as winget's searches and downloads.

## Roadmap

- Also clean up leftovers that need administrator rights ([proposal](docs/proposals/uninstall.md)).
- Say when an install or update makes an app start with Windows, and offer to turn that off.
- When an update fails, offer the fix, not only the reason.

What WinOrchard won't become, and why: [decision 0005](docs/decisions/0005-updates-and-safe-removal.md).

## Building from source

You need Windows 10/11, [Rust](https://rustup.rs) (MSVC toolchain) with Visual Studio Build Tools, and
[Node.js](https://nodejs.org).

```powershell
git clone https://github.com/nqble/winorchard.git
cd winorchard
npm install
npm run dev           # run it, with live reload of the screens
npm test              # Rust and UI tests
npm run check:types   # type-check the window's code
npm run format        # format the code (Prettier + rustfmt); CI checks it
npm run build         # installer in src-tauri/target/release/bundle/nsis/
```

**Developer mode** in Settings has sample data and simulated runs, to try every screen without touching your PC.

Built with [Tauri](https://tauri.app) (Rust + Windows' own web view), [Preact](https://preactjs.com) with TypeScript,
[Tailwind CSS](https://tailwindcss.com), [TanStack Query](https://tanstack.com/query) and
[tauri-specta](https://github.com/specta-rs/tauri-specta).

## Contributing

Contributions are welcome. For anything big, [open an issue](https://github.com/nqble/winorchard/issues) first. Start with
[CLAUDE.md](CLAUDE.md): how the code is written. Where every file lives: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Choices already made: [docs/decisions/](docs/decisions/README.md). How releases are built:
[docs/RELEASING.md](docs/RELEASING.md).

## License

[MIT](LICENSE). Third-party components keep their own licenses.
