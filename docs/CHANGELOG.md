# Changelog

Every release, newest first. An entry becomes the release's notes on GitHub, and the app shows them after the update:
see [RELEASING.md](RELEASING.md#release-notes) for the format.

## v1.3.2 — less waiting

### 🛠 Improved

- **App icons are kept when WinOrchard updates itself.** They were all read again each time, which took up to 15 seconds.
- **Opening the window doesn't check for updates again** when the last check was less than 10 minutes ago. “Check again” still does it right away.

### 🐛 Fixed

- **The page behind the release notes is blurred evenly.** Headings and list text stayed sharp before.

## v1.3.1 — safer with administrator rights

### 🛠 Improved

- **Updating as administrator is safer.** WinOrchard first checks, in a folder only administrators can change, that the winget files it is about to use are Microsoft's own.

### 🐛 Fixed

- **The install folder of an app from an .msi file is left alone.** It could appear among the leftovers with a tick box.
- **Undo survives a power cut.** The list that leads to it is written to the disk at once.

## v1.3.0 — ask why an update failed

### ✨ New

- **Ask an AI app why an update failed.** Turn it on under Settings > AI apps and connect Claude, Cursor or another AI app that supports MCP. It can read failed updates, the installer's log and your installed apps, but can't change anything. Off by default.

### 🛠 Improved

- **A failed update gives the installer's own reason** when Windows Installer recorded one, instead of only a number.

### 🐛 Fixed

- **A missing uninstaller is named.** When an app's files were already deleted, WinOrchard only said that the uninstaller reported an error. Now it says what to do.
- **Apps installed for everyone update again** when their installer is made for one account by default, such as PhotoCraft's. It refused before.

## v1.2.2 — clearer Simplified Chinese

### 🛠 Improved

- **Simplified Chinese is translated anew.** Each thing now has one name everywhere, in the app and in the release notes.

## v1.2.1 — safer cleaning up

### 🛠 Improved

- **Unwanted shortcuts go to the Recycle Bin.** They were deleted for good, also one you made yourself during an install.
- **Undo stays** for as long as an app's page shows it, not only 30 days.

### 🐛 Fixed

- **Your own shortcuts stay.** WinOrchard could delete one you renamed during an install, one an update rewrote, or those on a desktop it couldn't read for a moment.
- **Undo is more reliable.** It never brings back an older copy of a folder, and the list of leftovers is no longer lost when it can't be read for a moment.
- **Leftovers are recognized better.** An app's folder with files in it, a startup entry that works again and a task that also does something else are left alone.
- **One prompt for several apps** also works without PowerShell 7.
- **Uninstalling reports the right result** more often, and no longer mistakes an app for another with a similar name.
- **Stop works** while a tool waits for its turn.

## v1.2.0 — cleaning up after uninstalled apps

### ✨ New

- **Clean up what an app left behind.** After an uninstall, its page lists shortcuts, startup entries and scheduled tasks that open nothing anymore, empty folders, and folders and registry keys with its settings and data. Tick what should go and press Remove. Settings and data are never ticked for you.
- **Undo puts it all back.** Files go to the Recycle Bin; registry keys, startup entries and tasks are saved first. What couldn't be put back isn't removed.
- **Your own files stay.** If the app's folder still has files in it, WinOrchard shows it but never removes it.
- **Traditional Chinese, and Windows' language at first start.** The window, tray menu and release notes are now also in 繁體中文. The first time it opens, WinOrchard uses the language Windows is in, if it has it.

### ⚡ Performance — v1.2.0 vs v1.1.0

- **The Tools tab is quicker.** It shows the tools found last time at once, while Topgrade looks again. That check now runs in four parts side by side and takes about a third of the time.

## v1.1.0 — the Installed tab, and uninstalling

### ✨ New

- **An Installed tab.** It lists every app on your PC, also those that didn't come from winget, with a box to find one.
- **Uninstall apps** from that tab, one after another in the queue. WinOrchard says beforehand if the app is open or others may need it, and checks afterwards that it is really gone.
- **Tools update like apps.** The System tab is now called Tools. Its tools go through the same queue, together with your apps, and each has a page with its live log. You can stop one that hangs, and try a failed one again.
- **Choose what "Update all" updates.** Leave a tool out on its page. The Microsoft Store, which updates every Store app at once, and Tailscale, which needs administrator rights, are left out until you include them.

### 🛠 Improved

- **A smaller queue.** Open, it leaves the page behind it usable however many apps are in it: failed apps come first, waiting and finished ones fold into one line each, and a bar shows how far it is.
- **Steadier app logos.** They no longer disappear for a moment after each check for updates.
- **Logos for Microsoft Store apps.** Most showed only a letter.
- **Long names in full** on an app's page. In a list, point at a name that is cut off to read the rest.
- **Easier with the keyboard.** The arrow keys, Home and End move through the tabs, and you can always see which button is selected.

## v1.0.0 — the first official release

WinOrchard updates, installs and looks after your Windows apps in one window, on top of winget. Coming from the preview? Download this version once; from now on WinOrchard updates itself.

### ✨ New

- **WinOrchard updates itself.** One click in the title bar downloads the new version, installs it out of sight and opens it again.
- **Nothing else to install.** winget's PowerShell module comes with WinOrchard.
- **A queue.** Press Update on as many apps as you like, or install new ones meanwhile: they run one after another, with progress in the bottom right corner. Remove waiting apps, or try failed ones again.
- **Release notes.** They open once after an update, and any time from Settings.
- **No unwanted shortcuts.** Install apps without a desktop shortcut or Start menu entry: set it once in Settings, or choose each time. Updates can't put a desktop shortcut back. WinOrchard's own installer offers both choices too.
- **Report a problem** in Settings collects versions and recent errors. Check the text, then paste it into a GitHub issue.
- **Keeps running in the notification area.** Close the window and updates carry on, with their progress in the icon's tooltip. An idle window gives its memory back.
- **Animations** like those of Windows 11's own apps. They follow Windows' "Animation effects" setting.

### 🛠 Improved

- **Faster start.** App logos show at once, and checking for updates takes less time.
- **More app logos, and sharper ones.** Apps that showed a letter now get their logo from the Start menu.
- **Safer updates as administrator.** The part of WinOrchard that runs with those rights accepts less from outside.
- **Tidier Settings,** with the project, its version and its links on top.
- **A clearer logo.** WinOrchard is easier to recognize in the taskbar and the notification area.

### 🐛 Fixed

- **An app's progress stays** when you look at another app or tab while it updates.
- **Nothing jumps sideways** when Settings opens.
- **Losing the connection no longer stops the app.** "Check again" and the System tab did nothing until it was back.
- **The right reason when an update fails.** "The app is in use" also showed for other problems. The installer's own exit code is there too.
- **An update blocked by another app names it.** "The installer reported an error" becomes "Close Discord and try again", for example.
- **Windows' contrast themes work.** Switches showed no difference between on and off.
- **"Restart Windows to finish" shows when an installer asks for it.** It never did, and some of those updates showed as failed.
- **Errors are plain text.** They could contain codes like "[31;1m".
- **Apps installed only for you stay yours.** With an .msi installer, they could be updated as administrator, for the wrong account.
- **The list of updates no longer shows up empty** when it is read while being saved.
- **The System tab remembers which tools you switched off,** also after its window closed.
- **The System tab shows exactly what a tool will run.** For the Microsoft Store it showed only the check for updates.
- **The System tab works when Windows is in German, French, Spanish, Korean or Lithuanian,** and with more tools, such as JetBrains plugins and Neovim.
