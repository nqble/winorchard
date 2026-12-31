# 0006: AI apps may read WinOrchard, never act through it

**Decided:** 2026-12-31.

WinOrchard has a small MCP server (Model Context Protocol), so a person can ask the AI app they already use why an update
failed. The AI app starts `winorchard.exe --mcp` and talks to it over its input and output. It can read the newest
failures, the end of the installer's log, which programs use the app's files, waiting updates and installed apps.

- **Off until the person turns it on** in Settings > AI apps. The switch is read at each question, so turning it off
  works at once.
- **Reading only.** There is no tool that updates, removes or changes anything.
- **No network.** No port is opened, and nothing runs while no AI app is connected.
- The account's and PC's names are hidden, as in "Report a problem", and so are logins in web addresses, which cargo
  prints. Other secrets a tool prints aren't recognized. What an AI app reads usually goes to its provider; the switch
  says so.

**Why:** an installer's reason is often a number or a line deep in a log. This is the fourth step of
[0005](0005-updates-and-safe-removal.md), failures that offer the fix, for the many causes WinOrchard can't know. An AI app
people already have does that better than a chat built into WinOrchard, which would need an account or a key.

**Given up:**

- Updating or uninstalling through an AI app. Installer logs are written by strangers and could hold instructions for the
  AI; with reading only, the worst they can do is mislead an answer. winget has an MCP server of its own for installing.
- A library for the protocol. WinOrchard needs five kinds of messages; `mcp/protocol.rs` has them, for clients from before
  and after 2026-07-28.
- Staying connected while WinOrchard updates itself: its installer closes every running copy. The AI app starts it again.
