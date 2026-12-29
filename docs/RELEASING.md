# Releasing

A release is a version tag. The Release workflow (`.github/workflows/release.yml`) then runs the tests, builds the
installer, signs it for the in-app updater and puts everything in a **draft** release, with the version's entry from
[CHANGELOG.md](CHANGELOG.md) as its notes. Nothing reaches users until someone publishes the draft.

## Every release

1. Add an entry to [CHANGELOG.md](CHANGELOG.md) in the format below, and its translations to
   [CHANGELOG.zh-Hans.md](CHANGELOG.zh-Hans.md) and [CHANGELOG.zh-Hant.md](CHANGELOG.zh-Hant.md).
   `node tools/release-notes.mjs <version>` prints the finished notes, or says what is wrong.
2. Raise the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` and
   `src-tauri/tauri.conf.json` (the same number in all five).
3. When CI has passed on `main`, push a tag named `v<version>`.
4. Look over the draft: the notes, the installer, its `.sig` and `latest.json`. Then publish it. It must be a normal
   release, not a pre-release: the updater reads `releases/latest`.
5. Update an installed copy from inside the app, and check that it opens again with the release notes.

## Release notes

Every release has its own notes, always in this shape. The app shows them once after an update, and again from
Settings, so write them for users: what changed for them, in plain words.

```markdown
## v1.1.0 — a short title

An optional sentence or two for a big release.

### ✨ New

- **What it is.** What someone can do with it now.
```

Use only these sections, in this order, and leave out the empty ones:

| Heading                                 | For                                                           |
| --------------------------------------- | ------------------------------------------------------------- |
| `### ✨ New`                            | things you couldn't do before                                 |
| `### 🛠 Improved`                        | things that work better                                       |
| `### 🐛 Fixed`                          | bugs that are gone                                            |
| `### ⚡ Performance — vX.Y.Z vs vA.B.C` | speed and memory, measured (the part after " — " is optional) |
| `### 🧰 Under the hood`                 | changes for developers                                        |

- Each item starts with a bold summary. The app also understands `code` and `[links](https://…)`, nothing else.
- The tool adds the title, "Your settings … are kept" and which file to download, so leave those out.
- Every entry is also translated, with the same sections and items, in CHANGELOG.zh-Hans.md (`### ✨ 新增`, `🛠 改进`,
  `🐛 修复`, `⚡ 性能`, `🧰 内部改动`) and CHANGELOG.zh-Hant.md (`### ✨ 新增`, `🛠 改進`, `🐛 修復`, `⚡ 效能`,
  `🧰 內部改動`). GitHub gets all three languages in one release; the app shows the one it is set to.
- The list of sections lives in `ui/releaseNotes/format.ts`. A test checks every entry of the changelog.

## How the app updates itself

The app looks for a newer version when it opens (Settings can turn that off) and shows **Update WinOrchard** in the
title bar. One click downloads the update, checks its signature, installs it with the installer hidden
(`installMode: quiet`) and starts WinOrchard again. While other apps are being updated, it waits for them first.
Development builds and local builds have no updater.

## One-time setup

The updater only accepts files signed with WinOrchard's own key, which never goes in the repository:

1. Make the key with `npx tauri signer generate`, with a password, and keep a private backup of both. **Without them,
   no installed copy can ever be updated again**; anyone who has them can ship updates to every user.
2. In the repository's settings: the secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and
   the variable `TAURI_SIGNING_PUBLIC_KEY` with the public key.

This is not a Windows code signature. Without one, SmartScreen warns when someone runs the downloaded installer; updates
from inside the app don't show that warning.

The workflows name each GitHub action by its commit, so a changed tag can't bring other code near the signing key. To
update one, look up the new commit (`gh api repos/<owner>/<action>/commits/<tag> -q .sha`) and read what changed.

## Shortcuts

The installer's last page offers a desktop shortcut and a Start menu entry (`src-tauri/installer/hooks.nsh`). Installing
again starts from the earlier choice; a silent install over an existing one, and WinOrchard's own update, leave
shortcuts as they are. `/S /NS` installs silently without either.
