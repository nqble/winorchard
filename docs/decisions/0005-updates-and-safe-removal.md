# 0005: keep apps up to date, and remove them without risk

**Decided:** 2026-12-24.

WinOrchard keeps apps up to date, and when one is removed, it is really gone, without risking the person's own files.
New features serve one of those two. In this order:

1. **Uninstalling** (1.1.0).
2. **What an app left behind, with Undo** ([proposal](../proposals/uninstall.md)), startup entries and scheduled tasks
   of the person's own account included.
3. **"Now starts with Windows"**, with a way to turn it off, on an app's page after an install or update added a startup
   entry. WinOrchard looks before and after, as it does for shortcuts.
4. **Failures that offer the fix**, not only the reason.

**Why:** good tools for many package managers exist already, so being another one helps nobody. Tried with made-up apps,
an uninstall through winget alone left two data folders, a registry key, a shortcut, a startup entry and a scheduled task.
A tool that did find those also offered to delete a whole folder with other files in it, because the app had been
installed there. Finding leftovers is common; removing them safely isn't.

**Given up:**

- More package managers, scheduled updates, cloud backup and a command line. Other tools do these well.
- Watching for new startup entries in the background. It would break "about 0% CPU when idle", and Windows 11 can notify
  about them itself.
- Searching the PC for leftovers of apps removed earlier. Without a look before the uninstall there is only a name to go
  by, and a guess can delete the wrong thing.
- Cleaning the registry in general, and disk tools.
