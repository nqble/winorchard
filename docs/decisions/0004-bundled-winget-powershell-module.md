# 0004: ship the winget PowerShell module with the app

**Decided:** 2026-12-22.

WinOrchard bundles Microsoft's `Microsoft.WinGet.Client` PowerShell module (`src-tauri/resources/winget/`) and puts
it first on `PSModulePath` for every PowerShell it starts. The administrator helper loads a copy instead, which it
makes in a folder only administrators can open and checks for Microsoft's signatures (`elevated.rs`).

**Why:** the module is not part of Windows or the App Installer package. Without it, a first launch on a clean PC
failed every winget call with a raw `Import-Module` error, even though winget itself worked. Bundling it also keeps
the administrator helper working when the UAC prompt is answered with a different administrator account, which
cannot see modules installed for the signed-in user.

**Given up:** about 4 MB in the installer and 22 MB once installed. Only the x64 files for both PowerShell runtimes are kept: .NET 8 for
PowerShell 7 and .NET Framework 4.8 for Windows PowerShell 5.1. The bundled module version has to move with WinGet
releases, so updating it is part of any release that changes which WinGet version the app targets. The files stay
under Microsoft's MIT license; `LICENSE.txt` and `NOTICE.txt` sit next to the module. `.gitattributes` marks the folder
`-text` so Git keeps their original bytes and Microsoft's signatures stay valid.
