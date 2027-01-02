//! Everything WinOrchard asks winget: installed apps with updates, catalog search, update and install.
//! Talks to winget through the Microsoft.WinGet.Client PowerShell module (structured results, not console text).
//! Ranking search results is in `rank.rs`; turning winget's error codes into plain words is in `errors.rs`,
//! with the installer's own words from `installer_reason.rs`, and its log from `installer_log.rs`.

pub mod cache;
pub mod details;
pub mod errors;
pub mod installer_log;
pub mod installer_reason;
pub mod last_check;
pub mod parts;
pub mod rank;

use serde::{Deserialize, Serialize};
use specta::Type;

use self::last_check::LAST_CHECK;
use crate::uninstall::entries::{self, Entry};
use crate::{debug, powershell, uninstall};

/// Every script starts like this: stop on the first error, print UTF-8, load winget's module. `powershell.rs`
/// passes the folder of the bundled module in `WINORCHARD_PSMODULES`; moving it to the front of `PSModulePath`
/// here (rather than before PowerShell starts) wins over the profile folders PowerShell 7 adds at startup.
pub const PRELUDE: &str = "$ErrorActionPreference='Stop';\
    [Console]::OutputEncoding=[Text.Encoding]::UTF8;\
    if($env:WINORCHARD_PSMODULES){$env:PSModulePath=$env:WINORCHARD_PSMODULES+';'+$env:PSModulePath};\
    Import-Module Microsoft.WinGet.Client;";

/// Asking an app whether it has an update is the slow part. winget knows no newer version of an app without a source
/// (more than half of a typical PC's list), so those aren't asked.
const LIST_INSTALLED: &str = "@(Get-WinGetPackage | ForEach-Object {\
    $s=[string]$_.Source;\
    $a=if($s -and $_.IsUpdateAvailable){[string]($_.AvailableVersions | Select-Object -First 1)}else{$null};\
    [pscustomobject]@{Name=$_.Name;Id=$_.Id;Version=[string]$_.InstalledVersion;Available=$a;Source=$s}\
    }) | ConvertTo-Json -Depth 3 -Compress";

/// The most search results winget is asked for.
const MAX_SEARCH_RESULTS: u32 = 50;

/// Updates `$app` (the options for winget's command). Some .msi installers are for one account unless told otherwise,
/// and refuse to replace a copy that is for everyone; winget doesn't tell them. Only an .msi knows `ALLUSERS`, so
/// winget is asked for that type, and says at once when the app has none. It is asked for the newest version by name:
/// otherwise it goes back to an older one that has the type. Used here and by the helper in `elevated.rs`.
pub const UPDATE_APP: &str = "function Update-App($app,$forEveryone){\
    if($forEveryone){$newest=Get-WinGetPackage -Id $app.Id -MatchOption Equals | Select-Object -First 1 |\
        ForEach-Object {$_.AvailableVersions} | Select-Object -First 1};\
    if($newest){foreach($type in 'Wix','Msi'){\
        $result=Update-WinGetPackage @app -Version $newest -InstallerType $type -Custom 'ALLUSERS=1';\
        if([string]$result.Status -ne 'NoApplicableInstallers'){return $result}}};\
    Update-WinGetPackage @app};";

/// An app as the window shows it: installed (with an update) or found in the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub name: String,
    pub id: String,
    /// Installed version for an update, catalog version for a search result. "Unknown" when Windows can't tell.
    pub version: String,
    /// The newer version, for updates only.
    pub available: Option<String>,
    /// "winget" or "msstore"; "topgrade" for a command-line tool in the queue.
    pub source: String,
}

/// How an update or install ended.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub success: bool,
    /// Plain words for a person; empty on success.
    pub message: String,
    pub restart_needed: bool,
    /// winget's own error code, like "0x8A15005F", for searching.
    pub code: Option<String>,
}

/// One row as the PowerShell scripts print it (PascalCase keys).
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    name: String,
    id: String,
    version: Option<String>,
    available: Option<String>,
    source: Option<String>,
}

/// Installed apps that have a newer version, sorted by name. The same winget call lists every installed app, which is
/// kept too (`cache::installed_file`), for the Installed tab and so Discover can mark what is already installed.
pub fn list_updates() -> Result<Vec<Package>, String> {
    LAST_CHECK.forget();
    let script = format!("{PRELUDE}{LIST_INSTALLED}");
    let installed = debug::timed(
        "winget installed apps",
        || {
            powershell::run(&script, &[])
                .and_then(|json| parse_rows(&json))
                .map(parts::without_parts)
                .map(uninstall::store::without_removed)
        },
        |found| format!("{} found", found.len()),
    )?;
    let updates = only_updates(&installed);
    debug::log(&format!("winget updates: {} found", updates.len()));
    cache::save(&cache::default_file(), &updates);
    cache::save(&cache::installed_file(), &installed);
    LAST_CHECK.note();
    Ok(updates)
}

fn only_updates(installed: &[Package]) -> Vec<Package> {
    installed.iter().filter(|p| p.available.is_some()).cloned().collect()
}
/// Catalog search, best matches first (see `rank.rs`).
pub fn search(query: &str) -> Result<Vec<Package>, String> {
    let script = format!(
        "{PRELUDE}@(Find-WinGetPackage -Query $env:WINORCHARD_QUERY | Select-Object -First {MAX_SEARCH_RESULTS} | \
         ForEach-Object {{[pscustomobject]@{{Name=$_.Name;Id=$_.Id;Version=[string]$_.Version;\
         Available=$null;Source=[string]$_.Source}}}}) | ConvertTo-Json -Depth 3 -Compress"
    );
    let results = debug::timed(
        &format!("winget search \"{query}\""),
        || powershell::run(&script, &[("WINORCHARD_QUERY", query)]).and_then(|json| parse_rows(&json)),
        |found| format!("{} results", found.len()),
    )?;
    Ok(rank::best_first(results, query))
}

/// What the queue does with an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Update,
    Install,
    Uninstall,
}

/// Whether Windows Installer put the app there for everyone, so that its update has to be for everyone too.
pub fn is_msi_for_everyone(installed: &[Entry], package: &Package) -> bool {
    entries::of_app(installed, &package.id, &package.name).is_some_and(Entry::is_msi_for_everyone)
}

/// Updates, installs or uninstalls one app. Runs with the current user's rights.
pub fn run_action(action: Action, package: &Package) -> Outcome {
    let id = package.id.as_str();
    let (cmdlet, command) = match action {
        Action::Update => ("Update-WinGetPackage", UPDATE),
        Action::Install => ("Install-WinGetPackage", "Install-WinGetPackage @a"),
        Action::Uninstall => return uninstall::run(package),
    };
    let for_everyone = action == Action::Update && is_msi_for_everyone(&entries::all(), package);
    let script = format!("{PRELUDE}{UPDATE_APP}{}", action_script(command));
    let env = action_environment(package, for_everyone);
    let result = debug::timed(
        &format!("{cmdlet} {id}"),
        || powershell::run(&script, &env).and_then(|json| parse_outcome(&json)),
        describe_outcome,
    );
    if let Ok(outcome) = &result
        && !outcome.success
    {
        debug::problem(&format!("{cmdlet} {id}: {}", outcome.message));
    }
    result.unwrap_or_else(|message| Outcome {
        success: false,
        message,
        restart_needed: false,
        code: None,
    })
}

/// The command of an update for `action_script`; it needs `UPDATE_APP`.
const UPDATE: &str = "Update-App $a $env:WINORCHARD_FOR_EVERYONE";

/// What `action_script` and `UPDATE` read.
fn action_environment(package: &Package, for_everyone: bool) -> [(&str, &str); 3] {
    [
        ("WINORCHARD_ID", &package.id),
        ("WINORCHARD_SOURCE", &package.source),
        ("WINORCHARD_FOR_EVERYONE", if for_everyone { "1" } else { "" }),
    ]
}

/// Runs `command` with `$a`, the options for the app in the environment variables, and prints a `RawOutcome`.
fn action_script(command: &str) -> String {
    format!(
        "$a=@{{Id=$env:WINORCHARD_ID;MatchOption='Equals';Mode='Silent'}};\
         if($env:WINORCHARD_SOURCE){{$a.Source=$env:WINORCHARD_SOURCE}};\
         $r={command};\
         $c=if($r.ExtendedErrorCode){{'0x{{0:X8}}' -f $r.ExtendedErrorCode.HResult}}else{{''}};\
         [pscustomobject]@{{Status=[string]$r.Status;Reboot=[bool]$r.RebootRequired;Code=$c;\
         Exit=[uint32]$r.InstallerErrorCode;Detail=[string]$r.ExtendedErrorCode.Message}} | ConvertTo-Json -Compress"
    )
}

fn describe_outcome(outcome: &Outcome) -> String {
    let status = if outcome.success { "Ok" } else { "not done" };
    if outcome.restart_needed {
        format!("{status} (restart needed)")
    } else {
        status.to_string()
    }
}

/// What an update script prints.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawOutcome {
    status: String,
    reboot: bool,
    code: Option<String>,
    /// The installer's own exit code; 0 when it had none.
    exit: Option<u32>,
    detail: Option<String>,
}

fn parse_outcome(json: &str) -> Result<Outcome, String> {
    let raw: RawOutcome =
        serde_json::from_str(json.trim()).map_err(|e| format!("Unexpected answer from winget: {e}"))?;
    Ok(outcome(
        &raw.status,
        raw.reboot,
        raw.code,
        raw.exit,
        raw.detail.as_deref(),
    ))
}

/// What winget's answer means, whether it ran the normal way or in the administrator helper. winget's module never says
/// that a restart is needed (its `RebootRequired` is always false), so the installer's exit code decides.
pub fn outcome(status: &str, reboot: bool, code: Option<String>, exit: Option<u32>, detail: Option<&str>) -> Outcome {
    let code = code.filter(|c| !c.is_empty());
    let finishes_with_restart = errors::finishes_with_restart(code.as_deref(), exit);
    let restart_needed = reboot || finishes_with_restart;
    if status == "Ok" || finishes_with_restart {
        return Outcome {
            success: true,
            message: String::new(),
            restart_needed,
            code: None,
        };
    }
    Outcome {
        success: false,
        message: errors::explain(status, code.as_deref(), exit, detail),
        restart_needed,
        code,
    }
}

/// ConvertTo-Json prints nothing for no results and a bare object for one; accept all three shapes.
fn parse_rows(json: &str) -> Result<Vec<Package>, String> {
    let json = json.trim();
    if json.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<Row> = if json.starts_with('{') {
        vec![serde_json::from_str(json).map_err(|e| e.to_string())?]
    } else {
        serde_json::from_str(json).map_err(|e| e.to_string())?
    };
    let mut packages: Vec<Package> = rows.into_iter().map(to_package).collect();
    packages.sort_by_key(|p| p.name.to_lowercase());
    Ok(packages)
}

fn to_package(row: Row) -> Package {
    Package {
        name: row.name,
        id: row.id,
        version: row.version.unwrap_or_default(),
        available: row.available.filter(|a| !a.is_empty()),
        source: row.source.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apps_with_a_newer_version_are_updates() {
        let json = r#"[{"Name":"7-Zip","Id":"7zip.7zip","Version":"26.06","Available":null,"Source":"winget"},
                       {"Name":"Blender","Id":"BlenderFoundation.Blender","Version":"5.1.2","Available":"5.3.1","Source":"winget"}]"#;
        let updates = only_updates(&parse_rows(json).unwrap());
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].name, "Blender");
    }

    /// Runs the real script on made-up apps, in place of the ones winget would list.
    #[cfg(windows)]
    #[test]
    fn the_list_has_every_app_but_only_asks_those_with_a_source_for_updates() {
        let apps = "$script:asked=@();\
            function New-App($id,$source,$newer){\
                [pscustomobject]@{Name=$id;Id=$id;InstalledVersion='1.0';Source=$source;AvailableVersions=@($newer,'1.0')} |\
                Add-Member ScriptProperty IsUpdateAvailable {$script:asked+=$this.Id;$this.AvailableVersions[0] -ne '1.0'} -PassThru};\
            function Get-WinGetPackage{New-App 'Old' 'winget' '2.0';New-App 'Current' 'winget' '1.0';New-App 'Local' $null '2.0'};";
        let asked = "if(($script:asked -join ',') -ne 'Old,Current'){throw \"asked: $script:asked\"}";
        let json = powershell::run(&format!("{apps}{LIST_INSTALLED};{asked}"), &[]).unwrap();
        let available: Vec<_> = parse_rows(&json)
            .unwrap()
            .into_iter()
            .map(|app| (app.name, app.available))
            .collect();
        let expected = [("Current", None), ("Local", None), ("Old", Some("2.0"))];
        assert_eq!(
            available,
            expected.map(|(name, newer)| (name.into(), newer.map(Into::into)))
        );
    }

    #[test]
    fn no_output_means_no_packages() {
        assert!(parse_rows("  \r\n").unwrap().is_empty());
    }

    #[test]
    fn a_single_result_comes_back_as_an_object() {
        let json = r#"{"Name":"OBS Studio","Id":"OBSProject.OBSStudio","Version":"33.0.1","Available":"33.0.3","Source":"winget"}"#;
        let packages = parse_rows(json).unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].available.as_deref(), Some("33.0.3"));
    }

    #[test]
    fn rows_are_sorted_by_name_and_empty_available_is_none() {
        let json = r#"[{"Name":"zoom","Id":"Zoom.Zoom","Version":"1","Available":"","Source":"winget"},
                       {"Name":"Blender","Id":"BlenderFoundation.Blender","Version":"5.1.2","Available":"5.1.3","Source":"winget"}]"#;
        let packages = parse_rows(json).unwrap();
        assert_eq!(packages[0].name, "Blender");
        assert_eq!(packages[1].available, None);
    }

    #[test]
    fn a_failed_update_gets_plain_words_and_its_code() {
        let json = r#"{"Status":"InstallError","Reboot":false,"Code":"0x8A15005F","Detail":""}"#;
        let outcome = parse_outcome(json).unwrap();
        assert!(!outcome.success);
        assert!(outcome.message.contains("install folder"));
        assert_eq!(outcome.code.as_deref(), Some("0x8A15005F"));
    }

    /// Runs the real script on a made-up update, with a result like the one winget's module gives.
    #[cfg(windows)]
    #[test]
    fn a_failed_installer_says_how_it_ended() {
        let update = "function Test-Update($Id,$MatchOption,$Mode,$Source){\
            [pscustomobject]@{Status='InstallError';RebootRequired=$false;InstallerErrorCode=[uint32]1603;\
            ExtendedErrorCode=[Runtime.InteropServices.COMException]::new('',0x8A150049)}};";
        let env = [("WINORCHARD_ID", "A.A"), ("WINORCHARD_SOURCE", "winget")];
        let json = powershell::run(&format!("{update}{}", action_script("Test-Update @a")), &env).unwrap();
        assert_eq!(
            parse_outcome(&json).unwrap().message,
            "The installer reported an error. (0x8A150049, exit code 1603)"
        );
    }

    fn orchard() -> Package {
        Package {
            name: "Orchard".into(),
            id: "Some.Orchard".into(),
            version: "1.0".into(),
            available: Some("3.0".into()),
            source: "winget".into(),
        }
    }

    /// Runs the real update on a made-up app: 3.0 has an installer of type `newest`, 2.0 a Wix one. Like winget, it
    /// goes back to 2.0 when no version is named. Returns how it ended, and each try's version, type and extra option.
    #[cfg(windows)]
    fn update_of(newest: &str, for_everyone: bool) -> String {
        let winget = "$script:tries=@();\
            function Get-WinGetPackage($Id,$MatchOption){\
                if($Id -eq 'Some.Orchard'){[pscustomobject]@{AvailableVersions=@('3.0','2.0','1.0')}}};\
            function Update-WinGetPackage($Id,$MatchOption,$Mode,$Source,$Version,$InstallerType,$Custom){\
                $script:tries+=\"$Version $InstallerType $Custom\".Trim();\
                $got=if(-not $InstallerType -or $InstallerType -eq $env:NEWEST){'3.0'}\
                    elseif(-not $Version -and $InstallerType -eq 'Wix'){'2.0'};\
                $status=if($got){\"Got $got\"}else{'NoApplicableInstallers'};\
                [pscustomobject]@{Status=$status;ExtendedErrorCode=@{HResult=0;Message=$script:tries -join ', '}}};";
        let app = orchard();
        let mut env = action_environment(&app, for_everyone).to_vec();
        env.push(("NEWEST", newest));
        let json = powershell::run(&format!("{winget}{UPDATE_APP}{}", action_script(UPDATE)), &env).unwrap();
        let raw: RawOutcome = serde_json::from_str(&json).unwrap();
        format!("{}: {}", raw.status, raw.detail.unwrap())
    }

    #[cfg(windows)]
    #[test]
    fn only_an_msi_is_told_that_it_is_for_everyone_and_the_newest_version_is_installed() {
        assert_eq!(update_of("Wix", true), "Got 3.0: 3.0 Wix ALLUSERS=1");
        assert_eq!(
            update_of("Msi", true),
            "Got 3.0: 3.0 Wix ALLUSERS=1, 3.0 Msi ALLUSERS=1"
        );
        assert_eq!(
            update_of("Exe", true),
            "Got 3.0: 3.0 Wix ALLUSERS=1, 3.0 Msi ALLUSERS=1, ",
            "the normal way"
        );
        assert_eq!(update_of("Wix", false), "Got 3.0: ", "not installed for everyone");
    }
    #[test]
    fn an_update_is_for_everyone_only_when_the_installed_msi_is() {
        use crate::uninstall::entries::{Place, tests::entry};
        let app = orchard();
        let mut installed = entry(Place::Machine64, "{1234}", "Orchard");
        assert!(!is_msi_for_everyone(&[installed.clone()], &app), "another installer");
        installed.windows_installer = true;
        assert!(is_msi_for_everyone(&[installed.clone()], &app));
        installed.own_account = true;
        assert!(!is_msi_for_everyone(&[installed], &app), "this account's");
        assert!(!is_msi_for_everyone(&[], &app));
    }

    /// winget's module never sets its own restart flag, so the installer's exit code has to say it.
    #[test]
    fn an_installer_that_asks_for_a_restart_is_done_and_needs_one() {
        let finished = r#"{"Status":"Ok","Reboot":false,"Code":"","Exit":3010,"Detail":""}"#;
        let restarting = r#"{"Status":"InstallError","Reboot":false,"Code":"0x8A15010B","Exit":1641,"Detail":""}"#;
        for json in [finished, restarting] {
            let outcome = parse_outcome(json).unwrap();
            assert!(outcome.success && outcome.restart_needed, "{json}");
        }
        let first = r#"{"Status":"InstallError","Reboot":false,"Code":"0x8A15010A","Exit":8,"Detail":""}"#;
        assert!(
            !parse_outcome(first).unwrap().success,
            "it hasn't installed anything yet"
        );
        let plain = r#"{"Status":"Ok","Reboot":false,"Code":"","Exit":0,"Detail":""}"#;
        assert!(!parse_outcome(plain).unwrap().restart_needed);
    }

    #[test]
    fn a_successful_update_keeps_the_restart_flag() {
        let outcome = parse_outcome(r#"{"Status":"Ok","Reboot":true,"Code":"","Detail":""}"#).unwrap();
        assert!(outcome.success && outcome.restart_needed);
    }

    #[test]
    fn the_bundled_module_goes_first_before_importing_winget() {
        let bundled = PRELUDE.find("WINORCHARD_PSMODULES").unwrap();
        let imported = PRELUDE.find("Import-Module Microsoft.WinGet.Client").unwrap();
        assert!(bundled < imported);
    }
}
