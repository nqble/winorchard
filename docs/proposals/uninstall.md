# Proposal: uninstall apps and clean up what they leave behind

**Status: approved 2026-12-22, with the answers in section 6.** Built so far: steps 1 to 5 (section 5).
Released from 1.1.0 on. Changed 2026-12-24 with [decision 0005](../decisions/0005-updates-and-safe-removal.md): startup
entries and the account's own scheduled tasks come with the first cleanup, and an install folder with files in it can't be
ticked. What lasts becomes a decision in [`docs/decisions/`](../decisions/README.md).

## In short

- A new **Installed** tab lists every app, with an **Uninstall** button. Uninstalling goes through the queue.
- winget does the uninstalling. WinOrchard then checks that the app is really gone, because winget can't always tell.
- WinOrchard compares the PC before and after, and shows what stayed. It removes only what the person ticks.
- Ticked from the start: only things that are empty or point to something that is gone. Settings and data never are.
- An install folder that still has files in it is shown, but WinOrchard never removes it.
- Files go to the Recycle Bin, registry keys are saved first, and **Undo** puts both back.
- Anything that needs administrator rights comes in a later step, with its own narrow helper.

## 1. What the person sees

### Where installed apps live

| Option                              | For                                         | Against                                                  |
| ----------------------------------- | ------------------------------------------- | -------------------------------------------------------- |
| **A. An Installed tab** (recommend) | Easy to find; room for leftovers            | A fourth tab                                             |
| B. A switch above the Updates list  | No new tab                                  | Mixes "what needs doing" with "everything"; easy to miss |
| C. Only on an app's Discover page   | Least work; the page already says Installed | Apps outside winget's catalog can't be reached           |

Order: **Updates, Installed, Discover, Tools**. The list is already known: the update check saves every installed app
(`installed-cache.json`), so the tab opens at once and costs no extra winget call.

The list leaves out what isn't an app to a person: Windows' own entries (`SystemComponent`, which winget skips itself), and
Store packages that are frameworks (`winget/parts.rs`). A Store package that Windows marks as not removable is listed; step
3 must not offer to uninstall it.

### Step by step

1. **Pick an app.** The page looks like the one on Updates: name, publisher, version, Details card. The main button is
   **Uninstall**. It is a normal button, not the accent one: nothing here should invite a click.
2. **Confirm.** The question takes the buttons' place as one wide strip: the question and its hints on the left, **Cancel**
   (which has the focus) and **Uninstall** on the right. A line appears only when there is something to know:
   - the app is open (a running program lies in its install folder);
   - its uninstaller has no silent mode, so it shows its own window;
   - it is a runtime that other apps may need.
3. **Wait.** The app joins the queue, and the page and the card show it as they show updates.
4. **See what stayed.** The app's page turns into **Left behind**, with two groups:
   - **No longer used**: empty folders, and shortcuts, startup entries or scheduled tasks whose program is gone. Ticked.
   - **Settings and data**: folders and registry keys with something in them. Not ticked. The install folder itself has no
     tick box, only **Show in File Explorer**: people install apps into folders that hold their own files.

   Each row has the full path, the size of a folder, and the reason it is listed. Folders can be opened in File Explorer.

5. **Remove or keep.** **Remove** acts on the ticked rows. **Keep all** closes the page.
6. **Undo.** After removing, the page shows the result with an **Undo** button until it is closed.

If nothing stayed, the page says so and the app leaves the list. If the window was closed meanwhile, the app waits at the
top of the Installed tab under **Left behind**, so nothing is lost and nothing pops up. Several apps can be uninstalled
one after another; each keeps its own page.

### Texts

Texts the app already has (Cancel, Installed, Waiting, Try again, Details, Restart Windows to finish.) are reused and not
listed. The Chinese needs a native speaker's review before it ships.

| Where                    | English                                                               | Simplified Chinese                                   |
| ------------------------ | --------------------------------------------------------------------- | ---------------------------------------------------- |
| Search box               | Search installed apps                                                 | 搜索已安装的应用                                     |
| Above the list           | {0} apps                                                              | {0} 个应用                                           |
| Button                   | Uninstall                                                             | 卸载                                                 |
| Button, screen readers   | Uninstall {0}                                                         | 卸载 {0}                                             |
| Question                 | Uninstall {0}?                                                        | 要卸载 {0} 吗？                                      |
| Question, app is open    | It's open. Unsaved work may be lost.                                  | 它正在运行，未保存的内容可能会丢失。                 |
| Question, no silent mode | Its uninstaller opens a window.                                       | 它的卸载程序会打开一个窗口。                         |
| Question, runtime        | Other apps may need it.                                               | 其他应用可能需要它。                                 |
| Not offered: a part      | WinOrchard needs this app.                                            | WinOrchard 需要此应用。                              |
| Not offered: other       | Uninstall it in Windows Settings.                                     | 请在 Windows“设置”中卸载。                           |
| Button for that          | Open Windows Settings                                                 | 打开 Windows 设置                                    |
| App's page               | Uninstalling…                                                         | 正在卸载…                                            |
| App's page, its window   | Finish in the uninstaller's window.                                   | 请在卸载程序的窗口中完成操作。                       |
| App's page               | Uninstalled.                                                          | 已卸载。                                             |
| Queue card               | Uninstalling {0}                                                      | 正在卸载 {0}                                         |
| Queue card, one app      | {0} is uninstalled                                                    | {0} 已卸载                                           |
| Queue card, mixed run    | {0} done                                                              | {0} 个完成                                           |
| Queue row                | Uninstalled                                                           | 已卸载                                               |
| Heading                  | Left behind                                                           | 残留项                                               |
| Nothing found            | Nothing left behind.                                                  | 没有残留项。                                         |
| Group                    | No longer used                                                        | 已失效                                               |
| Group                    | Settings and data                                                     | 设置和数据                                           |
| Under that group         | May include sign-ins, saved games and your own files.                 | 可能包含登录信息、游戏存档和您自己的文件。           |
| Reason                   | Empty folder                                                          | 空文件夹                                             |
| Reason                   | Opens {0}, which is gone                                              | 指向的 {0} 已不存在                                  |
| Reason                   | The app was installed here                                            | 应用曾安装在此处                                     |
| Reason                   | Named after the app and its publisher                                 | 以该应用及其发布者命名                               |
| Row button               | Show in File Explorer                                                 | 在文件资源管理器中显示                               |
| Buttons                  | Remove 1 item / Remove {0} items                                      | 移除 1 项 / 移除 {0} 项                              |
| Button                   | Keep all                                                              | 全部保留                                             |
| Result                   | Removed. Files are in the Recycle Bin.                                | 已移除。文件在回收站中。                             |
| Result, some failed      | {0} removed · {1} failed                                              | 已移除 {0} 项 · {1} 项失败                           |
| Button                   | Undo                                                                  | 撤消                                                 |
| Result of Undo           | Everything is back.                                                   | 已全部恢复。                                         |
| Failure                  | The app is still installed. Its uninstaller was cancelled or is open. | 应用仍已安装。其卸载程序已被取消，或仍处于打开状态。 |
| Failure                  | The uninstaller reported an error.                                    | 卸载程序报告了一个错误。                             |
| Failure                  | The uninstaller needs administrator rights.                           | 卸载程序需要管理员权限。                             |
| Failure                  | The uninstaller was cancelled.                                        | 卸载程序已被取消。                                   |
| Failure                  | Windows has no uninstaller for this app.                              | Windows 中没有此应用的卸载程序。                     |
| Failure                  | More than one version is installed. Uninstall it in Windows Settings. | 安装了多个版本。请在 Windows“设置”中卸载。           |

## 2. How uninstalling works

### What winget does

Read from [winget's source](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerCLICore/Workflows/UninstallFlow.cpp)
and its module (1.29) on 2026-12-22. `Uninstall-WinGetPackage` takes `-Mode Default|Silent|Interactive`; the module has
no option for the scope.

| Kind of app           | What winget runs                                                            | What that means here                                                             |
| --------------------- | --------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| Installer `.exe`      | `QuietUninstallString`; without one, `UninstallString`, even in silent mode | A window may appear. Say so in the question                                      |
| MSI                   | `msiexec /x`, with `/quiet` for Silent, `/passive` for Default              | `/quiet` has no window, so Windows may be unable to ask for administrator rights |
| Microsoft Store, MSIX | Windows removes the package for this account                                | No prompt                                                                        |
| Portable              | winget deletes its own files; for all accounts only as administrator        | A plain failure when it needs those rights                                       |

Four things follow from reading it:

1. **"Ok" only means the uninstaller ended with 0.** Many NSIS uninstallers
   [copy themselves to the temp folder and end at once](https://nsis.sourceforge.io/When_I_use_ExecWait_uninstaller.exe_it_doesn't_wait_for_the_uninstaller),
   while the copy still works. A cancelled one can end with 0 too. So WinOrchard checks for itself (below).
2. **Every other exit code counts as a failure, including good ones.** The installer codes
   [3010 and 1641](https://learn.microsoft.com/en-us/windows/win32/msi/error-codes) mean "done, restart needed", and 1605
   means the product isn't installed. winget's result doesn't fill in `RebootRequired` for them, so WinOrchard reads
   `UninstallerErrorCode` itself.
3. **An app with several installed versions is refused.** It gets its own message.
4. **Apps outside the catalog can't be found by id.** `Get-WinGetPackage -Id 'ARP\…' -MatchOption Equals` ends with
   `CatalogError`. Listing all apps, picking the one whose id is exactly equal, and handing that object to
   `Uninstall-WinGetPackage` avoids the search. The listing took about a second. Tested with
   real apps on 2026-12-23 (section 5).

### The run

Uninstalling is a third `Action` in the queue, so it never runs beside an install:

1. Look at the PC before (section 3).
2. Run `Uninstall-WinGetPackage` with the exact object. Mode Silent, except **Default for an MSI installed for all
   accounts**, whose small progress window lets Windows ask for administrator rights.
3. Wait until an uninstall entry has disappeared: up to 60 seconds after a silent uninstaller, up to 10 minutes after one
   with a window. This looks once a second, only during the run.
4. Then ask winget for its list once more. The app is off it: done. Still on it: the entry may have been another app's, so
   wait on, and ask again when the next one goes, when winget gave no answer and when the time is up. Still on it then: the message "The app is still
   installed…", whatever winget said before.
5. Look again, and work out what stayed.

**Which entry is it, beforehand?** The question's hints, the MSI mode and the waiting time need the app's entry before it
is gone. An app outside the catalog has the entry's place and name in its id. For a catalog app it is the entry with the
catalog's product code, or else the only one with exactly the app's name. If that finds none or several, there are no
hints, the mode is Silent and the wait is the long one; an MSI that then fails for lack of rights (1730, 1925) runs once
more in Default mode. A wrong match here costs a hint, never a file: section 3 doesn't use it.

An uninstall that was cut off is **never** resumed or offered again after a restart, unlike updates.

### The administrator prompt

| Option                                          | For                                                                 | Against                                                          |
| ----------------------------------------------- | ------------------------------------------------------------------- | ---------------------------------------------------------------- |
| **A. Each uninstaller asks itself** (recommend) | Windows' prompt names the app's own publisher; nothing new to trust | One prompt per app that needs it                                 |
| B. The shared helper also uninstalls            | One prompt for several apps                                         | Runs whatever command an uninstall entry names, as administrator |

An uninstall entry is a command line, and entries for one account can be written by any program running in it. Running
them with rights the person gave to WinOrchard would be a way around Windows' prompt. The helper therefore stays as it
is: updates only. People rarely uninstall many apps at once; if they turn out to, B can return for MSI products only,
where Windows Installer, not a stored command, decides what runs.

### Not offered

- **What WinOrchard runs on:** itself, App Installer (winget), PowerShell 7 and the WebView2 Runtime.
- **What Windows says not to remove:** entries with `NoRemove`, and Store packages marked as not removable.

## 3. Finding what stayed

### Knowing which app it was

The match used beforehand isn't good enough to delete anything by. On the PC this was tried on, about 3 in 5 catalog apps had a
product code that matched an entry; the rest had none, or had a version the catalog doesn't know. Matching by name would
be a guess, and a guess is a bad basis for deleting things.

So WinOrchard does what `shortcuts.rs` already does: **look before and after**. Before, it copies all uninstall entries
(three places in the registry) and lists shortcuts, startup entries, scheduled tasks and App Paths with the program each opens. After,
**the entry that disappeared is the app**. That gives its exact name, publisher and install folder.

Something else can disappear in the same minute, so the entry must also have the app's product code or name. Others that
went with it count only if they share its publisher or install folder. If no entry fits, WinOrchard looks for nothing and
says "Uninstalled."

### Evidence

| Evidence                                                                              | Trust  | Shown as                                                                        |
| ------------------------------------------------------------------------------------- | ------ | ------------------------------------------------------------------------------- |
| Opened a program in the install folder, and that program is gone                      | Strong | No longer used, ticked                                                          |
| The entry's own `InstallLocation`, now without any file in it                         | Strong | No longer used, ticked                                                          |
| The entry's own `InstallLocation`, with files in it                                   | Strong | Shown without a tick box: mods, saves, projects or unrelated files may be there |
| `<Publisher>\<App>` with both names equal, in a known place, and no other app matches | Good   | Settings and data, not ticked                                                   |
| `<App>` alone with the exact name, two words or more, and no other app matches        | Good   | Settings and data, not ticked                                                   |
| Part of a name, a similar name, a publisher's folder, a date, the contents of a file  | Weak   | Never shown                                                                     |

Names are compared whole and without case, after removing what `icons.ps1` already removes (version, "(64-bit)") and
company endings such as "Inc." or "GmbH". Showing less is the safe mistake: a missed folder costs disk space, a wrong one
costs someone's work.

### Where it looks

| What               | Where                                                                                              | Rights needed  |
| ------------------ | -------------------------------------------------------------------------------------------------- | -------------- |
| Install folder     | Wherever the entry said                                                                            | Often admin    |
| Data folders       | `%APPDATA%`, `%LOCALAPPDATA%`, `%LOCALAPPDATA%\Programs`, `LocalLow`; one or two levels, no deeper | None           |
| Shared data        | `%ProgramData%`; one or two levels                                                                 | Admin          |
| Registry, account  | `HKCU\Software\<Publisher>\<App>` and `HKCU\Software\<App>`                                        | None           |
| Registry, PC       | The same under `HKLM\Software`, 64-bit and 32-bit                                                  | Admin          |
| Shortcuts          | Desktop and Start menu, own and shared                                                             | Shared: admin  |
| Startup, App Paths | `Run` keys, the Startup folder, `App Paths`                                                        | PC-wide: admin |
| Scheduled tasks    | Those whose program was in the install folder and is gone                                          | PC-wide: admin |
| Services           | Those whose program was in the install folder and is gone                                          | Admin          |

**Microsoft Store and MSIX apps are skipped.** Windows removes the data it
[redirected for the package](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes)
itself.

### Never offered

Checked in Rust, whatever the evidence says:

- An install folder that still has files in it.
- Windows' folder, a drive's root, the profile, and every known folder itself (`Program Files`, `AppData`, `Desktop`…).
- Anything inside Documents, Pictures, Music, Videos, Downloads, Saved Games, OneDrive or another synced folder.
- A folder that another installed app lies in, or whose name another installed app or its publisher also matches. This
  protects suites, shared launchers and game libraries.
- A publisher's folder or key itself, even when it ends up empty.
- Folders and keys named `Microsoft`, `Windows`, `Packages`, `Common Files`, `Package Cache`, `Installer`, `Temp`,
  `Classes`, `Policies` or `WOW6432Node`.
- Drivers, shared runtimes, and programs still running.
- Network drives, removable drives, and anything reached through a link.

## 4. Safety

1. **The window never sends a path.** Rust keeps the list it found and gives each row a number. Remove sends the list's
   number and the ticked rows, so nothing outside a list that was shown can be named.
2. **Everything is checked twice:** when found and right before it goes. If a row changed in between (a program is back,
   an empty folder has a file, another app was installed there), it stays and says so.
3. **Links are never followed.** Every folder on the way to a row, and the row itself, must be a real folder, not a
   symbolic link or junction. The path Windows gives for the opened folder
   ([`GetFinalPathNameByHandleW`](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew))
   must equal the path that was shown. Links inside a folder go to the Recycle Bin as links.
4. **Files go to the Recycle Bin** through
   [`IFileOperation`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags)
   with `FOFX_RECYCLEONDELETE` and `FOF_NO_CONNECTED_ELEMENTS`. What the bin can't take, Windows would delete for good, piece by
   piece. WinOrchard watches the operation and stops it at the first piece, so the folder stays whole and says why.
5. **Registry keys, startup entries and scheduled tasks are saved first,** in the journal. Not saved, not removed. Some
   tasks need administrator rights or a password to create, so WinOrchard first creates a switched-off copy and deletes
   it: a task that couldn't come back stays.
6. **A journal** for each app, `%LOCALAPPDATA%\WinOrchard\removed\<time>.json`, says what was removed and where it is now. It is written before each step, so a crash
   leaves a true record. **Undo** reads it: folders come back from the Recycle Bin, the rest from the export. It never
   overwrites something that exists again; it says so instead. Journals older than 30 days are deleted at the next
   removal, except those of pages that are still open.
7. **The log** gets counts and kinds. Paths contain the account's name, so "Report a problem" must hide them, with a test.
8. **Sample mode** covers all of this with made-up apps and leftovers, and never touches a file.

### What needs administrator rights

This is a separate, later step. Until then those rows aren't listed.

A **new** script in `elevated.rs`, with its own prompt, like the one that deletes shared shortcuts. It gets a fixed list
as base64 when it starts, takes no other orders, and answers row by row through `pipe.rs`. "Path checks in Rust" isn't
enough here: Rust runs without administrator rights, so the script repeats every check itself. It accepts only:

- a folder at most two levels below `Program Files`, `Program Files (x86)` or `ProgramData`, read from the part of the
  registry only administrators can change, with **no link on the way and no parent that a normal account could rename
  or replace**;
- a key two or three levels below `HKLM\Software`, never one from the list above;
- a shortcut in the two shared folders, or a value in the `Run` and `App Paths` keys;
- later still, a service or task by name, if its program is gone and it isn't a driver.

**The Recycle Bin doesn't fit here.** It belongs to an account: if someone else's administrator password was typed, the
files would land in that person's bin. And the calls that make sure nothing is deleted for good aren't available to a
plain script.

| Option                              | For                                                    | Against                                            |
| ----------------------------------- | ------------------------------------------------------ | -------------------------------------------------- |
| **A. A holding folder** (recommend) | A plain rename: instant, exact Undo, any administrator | Uses space until emptied; needs a line in Settings |
| B. The Recycle Bin                  | Familiar                                               | The two problems above                             |
| C. Delete for good                  | Simplest                                               | No Undo. Not acceptable                            |

The holding folder is `Program Files\WinOrchard\Removed`, where only administrators can write. Registry exports from
`HKLM` go there too: Undo must never load, as administrator, a file that a normal program could have changed. Only
folders on the same drive are offered, because moving to another drive would be a copy. The helper empties what is older
than 30 days whenever it next runs, and Settings gets the size and a **Delete** button.

The list travels in the command line, which Windows limits to about 32,000 characters. At most 40 rows go in one prompt.

As everywhere in WinOrchard, this can't protect against a program that already runs as the same account.

## 5. Building it

### Where the code goes

| File                             | What it does                                                                   |
| -------------------------------- | ------------------------------------------------------------------------------ |
| `src-tauri/src/uninstall/mod.rs` | One uninstall: look before, run winget, wait, look after                       |
| `uninstall/entries.rs`           | Windows' uninstall entries. `per_user.rs` uses it too, instead of its own copy |
| `uninstall/outcome.rs`           | Exit codes 3010, 1641 and 1605, and the messages for uninstallers              |
| `uninstall/store.rs`             | Whether a Store package is really gone, asked of Windows                       |
| `src-tauri/src/leftovers/mod.rs` | The lists found, kept in `leftovers.json` until they are dealt with            |
| `leftovers/find.rs`              | The places and the evidence                                                    |
| `leftovers/names.rs`             | Comparing app and publisher names                                              |
| `leftovers/guard.rs`             | "Never offered" and the path checks. The only way to a removal                 |
| `leftovers/remove.rs`, `undo.rs` | Recycle Bin, exports, the journal; and back                                    |
| `commands/uninstall.rs`          | The installed list, a question's facts, leftovers, remove, keep, undo          |
| `ui/installed/`                  | `Installed`, `InstalledAction`, `UninstallQuestion`, `installedList.ts`        |
| `ui/leftovers/`                  | `Leftovers` and `leftoverState.ts` (what is ticked, the button's text)         |

**Changes to what exists:**

- `winget::Action` gets `Uninstall`. Rust's `match`es then point out every place to extend. The window's code doesn't: it
  asks `action === 'install' ? … : …` in `queueState.ts`, `QueueCard.tsx` and `QueueAction.tsx`, which would call an
  uninstall an update. Turn those into a table with one row per action **first**.
- `Sample::action` takes `update: bool`; it needs the action itself.
- `cache.rs` gets `remember_uninstalled`, which takes the app off both saved lists.
- `in_use.rs`, proposed in pull request 24, already finds an app's folder from its uninstall entry and the programs that
  use it. If it is merged, the "It's open" line uses it, and its reading of entries moves to `entries.rs`.
- `shortcuts::Before` is for installs and updates only. Its folder walk can be shared.
- `CLAUDE.md` (principle 1), `README.md` ("Is it safe?") and `ARCHITECTURE.md` say WinOrchard only runs winget and what
  runs as administrator. They change in the same pull request that makes them untrue.
- **Dependency:** the Recycle Bin needs Windows' COM interfaces, which `windows-sys` doesn't have. The `windows` crate
  does, and is already in `Cargo.lock` through Tauri.

### Tests

Nothing in the tests uninstalls a real app or touches a real folder. `find`, `guard`, `remove` and `undo` take their
places as a parameter: a temporary folder tree and a test key under `HKCU\Software`, both deleted afterwards.

- **Names:** "Example Player 5.2 (64-bit)" is "Example Player"; "Example" isn't.
- **Finding:** made-up publisher "Example Software" with two apps. Uninstalling one never lists the shared folder or
  anything of the other.
- **Guard:** each line of "Never offered" has a case, plus `..`, 8.3 names, other upper and lower case, a trailing dot or
  space, `\\?\` paths, junctions above and inside, and a known folder that was moved.
- **Remove and Undo:** a folder and a key go and come back the same. Undo with something in the way changes nothing. A
  journal cut off at each step still leads to a correct Undo.
- **Someone's own files:** an app installed in a folder with unrelated files. After the uninstall that folder can't be ticked,
  and naming its row in a removal is refused.
- **Changed since shown:** a file added to an empty folder keeps it.
- **The run:** the real script with a made-up `Uninstall-WinGetPackage`, as the queue's tests do, for: 0 and gone, 0 and
  still there, gone after a delay, 3010, 1605, cancelled.
- **Helper script:** run without administrator rights on a temporary folder in place of Windows' own, as the test for
  shared shortcuts does. Anything not allowed is refused.
- **Window:** which rows are ticked; the queue's texts for each action, in every language.
- **By hand, before release, in Windows Sandbox or a virtual machine:** one app of each kind (NSIS, Inno Setup, MSI for
  all accounts, MSI for one account, Store, portable), with Yes and with No to Windows' prompt.

### Order

Each is one pull request that works by itself. Steps 1 to 5 are built; 6 is next. Sizes include tests: S is under 200 lines, M under 500, L under 900.

| #   | What                                                                           | Size |
| --- | ------------------------------------------------------------------------------ | ---- |
| 1   | The queue's texts as a table per action; no visible change                     | S    |
| 2   | The Installed tab, read-only, with sample apps                                 | M    |
| 3   | `entries.rs`; Uninstall through the queue, with the check that it is gone      | L    |
| 4   | Finding leftovers: names, places, guard; shown, but nothing can be removed yet | L    |
| 5   | Remove and Undo for the account's own files, keys, startup entries and tasks   | L    |
| 6   | The administrator step: holding folder, its Undo, its line in Settings         | L    |
| 7   | Services, and scheduled tasks that need administrator rights                   | M    |

After 3 there is something worth releasing. After 4, using it for a while shows whether the matches are right before
anything can be deleted. 6 and 7 can wait, or never come.

**Proven with real apps on 2026-12-23**, all gone afterwards with nothing left behind: portable (jq), MSI for all accounts
(PuTTY; also No to Windows' prompt), Inno Setup (CPU-Z), NSIS (NSIS itself), MSIX (NanaZip), and two made-up apps outside the
catalog: an MSI for one account and an uninstaller with a window. What that taught:

- Windows lists every MSI under "for everyone". Only `HKCU\Software\Microsoft\Installer\Products` tells whose it is.
- A No to the prompt comes back as 1603. The real reason (1730) is only in the event log.
- winget's background service can list a removed MSIX app for hours, so Windows is asked instead (`uninstall/store.rs`).

**Step 4 tried with made-up apps on 2026-12-24:** all six things one app left were found (two folders, a registry key, a
shortcut, a startup entry, a task) and nothing of its publisher's other app. A folder with someone's own files was shown only as
the place the app was installed. Looking
before and after takes 1 to 3 seconds each.

**Step 5 tried with the same apps on 2026-12-25:** all six things were removed in under 3 seconds and brought back in
under 2. The other app's data and the folder with someone's own files stayed. A 55 GB folder, too big for the bin, stayed whole.

## 6. Questions and answers

| #   | Question                                                               | Answer                                                                                       |
| --- | ---------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| 1   | Files that need administrator rights: Recycle Bin or a holding folder? | A holding folder, for an Undo that always works. The account's own files use the Recycle Bin |
| 2   | One tab more, or a switch on Updates?                                  | A tab                                                                                        |
| 3   | Uninstall several selected apps at once?                               | Not at first. The queue allows it later                                                      |
| 4   | One administrator prompt for several uninstalls?                       | No. Each uninstaller asks, under its own publisher's name                                    |
| 5   | Tick settings and data when the match is certain?                      | No. Certain that it's the app's isn't certain that it's unwanted                             |
| 6   | A setting to always remove leftovers without showing them?             | No                                                                                           |
| 7   | Search for leftovers of apps uninstalled earlier, as Pearcleaner does? | Not now. Without a "before" there is only the name to go by                                  |
| 8   | Close an open app before uninstalling it?                              | No. Say that it's open and let the person decide                                             |
| 9   | May the `windows` crate become a direct dependency?                    | Yes. It is already built as part of Tauri                                                    |
| 10  | Which version?                                                         | 1.1.0 with steps 1 to 3; leftovers in 1.2.0                                                  |
