//! Uninstalls one app: winget runs the app's own uninstaller, and WinOrchard then checks that the app is really gone,
//! because an uninstaller can end before its work does, or say "done" after a Cancel. The queue calls this
//! (`queue/mod.rs`); the design is in `docs/proposals/uninstall.md`.
//! No uninstaller gets administrator rights from WinOrchard: one that needs them asks Windows itself, by its own name.

pub mod entries;
mod outcome;
pub mod store;

use std::cell::Cell;
use std::time::{Duration, Instant};

use serde::Serialize;
use specta::Type;

use crate::queue::order::{self, Rank};
use crate::winget::{self, Outcome, Package};
use crate::{debug, in_use, powershell, sample};
use entries::Entry;
use outcome::{Answer, Next, done, failed};

/// For an uninstaller that keeps working after it ended: one without a window, and one a person has to click through.
const WAIT_SILENT: Duration = Duration::from_secs(60);
const WAIT_WITH_WINDOW: Duration = Duration::from_secs(10 * 60);
const LOOK_EVERY: Duration = Duration::from_secs(1);

const STILL_THERE: &str = "The app is still installed. Its uninstaller was cancelled or is open.";

/// Finds the app in winget's list by its exact id: a search by id fails for apps outside the catalog.
const FIND_APP: &str = "function Find-App{@(Get-WinGetPackage | Where-Object \
    {$_.Id -eq $env:WINORCHARD_ID -and [string]$_.Source -eq $env:WINORCHARD_SOURCE})};";

/// Windows Installer answers 1603 for every failure. If the reason was missing administrator rights (1730, 1925), it says so
/// only in the event log, as 10000 more.
const REAL_EXIT: &str = "function Get-RealExit($exit,$since){\
    if($exit -ne 1603){return $exit};\
    $why=@{LogName='Application';ProviderName='MsiInstaller';Id=11730,11925;StartTime=$since};\
    $event=Get-WinEvent -FilterHashtable $why -MaxEvents 1 -ErrorAction SilentlyContinue;\
    if($event){$event.Id-10000}else{$exit}};";

/// If winget can't list the apps afterwards, the app counts as listed: then `run_uninstaller` looks again itself.
const UNINSTALL: &str = "$since=Get-Date;$app=Find-App;$r=$null;$status='NotListed';$code='';$detail='';\
    if($app.Count -gt 1){$status='Several'}\
    elseif($app.Count -eq 1){\
        try{\
            $r=Uninstall-WinGetPackage -PSCatalogPackage $app[0] -Mode $env:WINORCHARD_MODE;\
            $status=[string]$r.Status;$e=$r.ExtendedErrorCode\
        }catch{$status='Failed';$e=$_.Exception};\
        if($e){$code='0x{0:X8}' -f $e.HResult;$detail=[string]$e.Message}};\
    try{$listed=(Find-App).Count -gt 0}catch{$listed=$true};\
    [pscustomobject]@{Status=$status;Code=$code;Exit=[uint32](Get-RealExit $r.UninstallerErrorCode $since);Detail=$detail;\
    Listed=$listed} | ConvertTo-Json -Compress";

const IS_LISTED: &str = "(Find-App).Count -gt 0";

/// Whether the window offers to uninstall an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Offer {
    Yes,
    /// WinOrchard runs on it, or it is WinOrchard.
    NeededHere,
    /// The app asked Windows not to offer it.
    Refused,
}

/// What a person should know before they say yes.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UninstallFacts {
    pub offer: Offer,
    pub opens_window: bool,
    /// A runtime that other apps may need.
    pub shared: bool,
}

pub fn facts(package: &Package) -> UninstallFacts {
    let entries = entries::all();
    let entry = entries::of_app(&entries, &package.id, &package.name);
    UninstallFacts {
        offer: offer(&package.id, entry),
        opens_window: entry.is_some_and(Entry::opens_window),
        shared: order::rank(package) == Rank::Runtime,
    }
}

/// Slow (it looks into every running program), so the window asks only once the question is open.
pub fn is_open(package: &Package) -> bool {
    !in_use::programs_using(&package.name).is_empty()
}

fn offer(id: &str, entry: Option<&Entry>) -> Offer {
    /// Starts of ids: from the catalog, from Windows' own list and of Store packages.
    const NEEDED: [&str; 9] = [
        r"winorchard",
        r"arp\user\x64\winorchard",
        r"microsoft.appinstaller",
        r"msix\microsoft.desktopappinstaller_",
        r"msix\microsoft.winget.source",
        r"microsoft.powershell",
        r"msix\microsoft.powershell",
        r"microsoft.edgewebview2runtime",
        r"arp\machine\x86\microsoft edgewebview",
    ];
    let is_sample = sample::is_sample_id(id);
    let id = id.to_lowercase();
    if !is_sample && NEEDED.iter().any(|start| id.starts_with(start)) {
        return Offer::NeededHere;
    }
    // Windows Security: the one app Windows lists but never removes.
    let is_fixed = id.starts_with(r"msix\microsoft.sechealthui_");
    if is_fixed || entry.is_some_and(|entry| entry.no_remove) {
        return Offer::Refused;
    }
    Offer::Yes
}

/// Uninstalls one app with the current user's rights. Blocks until the app is gone or that can't be expected any more.
pub fn run(package: &Package) -> Outcome {
    let before = entries::all();
    let entry = entries::of_app(&before, &package.id, &package.name);
    match offer(&package.id, entry) {
        Offer::Yes => {}
        Offer::NeededHere => return failed("WinOrchard needs this app.".into()),
        Offer::Refused => return failed("Uninstall it in Windows Settings.".into()),
    }
    let outcome = debug::timed(
        &format!("Uninstall {}", package.id),
        || run_uninstaller(package, entry, &before),
        |outcome| if outcome.success { "Ok" } else { "not done" }.into(),
    );
    outcome.unwrap_or_else(|message| {
        debug::problem(&format!("Uninstall {}: {message}", package.id));
        failed(message)
    })
}

fn run_uninstaller(package: &Package, entry: Option<&Entry>, before: &[Entry]) -> Result<Outcome, String> {
    let mode = if entry.is_some_and(asks_with_a_window) {
        "Default"
    } else {
        "Silent"
    };
    let store_packages = store::families();
    let mut answer = ask_winget(package, mode)?;
    if answer.next() == Next::AskForRights && mode == "Silent" {
        answer = ask_winget(package, "Default")?;
    }
    let restart_needed = match answer.next() {
        Next::Done { restart_needed } => return Ok(done(restart_needed)),
        Next::Failed(_) if entry.is_some_and(Entry::uninstaller_is_gone) => return Err(answer.uninstaller_is_gone()),
        Next::Failed(message) => return Err(message),
        Next::AskForRights => return Err(answer.failure()),
        Next::Wait { restart_needed } => restart_needed,
    };
    if entry.is_none() && store::is_removed(&package.id, &store_packages) {
        return Ok(done(restart_needed));
    }
    let missing = || count_missing(before, &entries::all());
    let longest = longest_wait(&package.id, entry);
    if wait_until_gone(missing, || is_listed(package), longest, LOOK_EVERY)? {
        return Ok(done(restart_needed));
    }
    Err(STILL_THERE.into())
}

/// An .msi installed for everyone needs administrator rights, and can only ask for them when it may show its window.
fn asks_with_a_window(entry: &Entry) -> bool {
    entry.windows_installer && !entry.own_account
}

fn longest_wait(id: &str, entry: Option<&Entry>) -> Duration {
    // Windows itself removes Store packages, and says so when it's done.
    if id.to_ascii_uppercase().starts_with(r"MSIX\") {
        return Duration::ZERO;
    }
    match entry {
        Some(entry) if !entry.opens_window() => WAIT_SILENT,
        _ => WAIT_WITH_WINDOW,
    }
}

fn count_missing(before: &[Entry], now: &[Entry]) -> usize {
    let is_there = |old: &Entry| now.iter().any(|entry| entry.place == old.place && entry.key == old.key);
    before.iter().filter(|old| !is_there(old)).count()
}

/// Waits for the app to leave winget's list. Asking winget is slow, so only when one more entry is `missing`: the first may
/// be another app's, or one of several this app has. Again at the next look if winget gave no answer, and once more at the
/// end, as it can be late.
fn wait_until_gone(
    missing: impl Fn() -> usize,
    is_listed: impl Fn() -> Result<bool, String>,
    longest: Duration,
    every: Duration,
) -> Result<bool, String> {
    let known = Cell::new(0);
    let is_gone = || {
        let now = missing();
        let answer = if now > known.get() { is_listed() } else { Ok(true) };
        if answer.is_ok() {
            known.set(now);
        }
        answer == Ok(false)
    };
    Ok(wait_until(is_gone, longest, every) || (missing() > 0 && !is_listed()?))
}

/// Looks at least once. Returns whether it happened in time.
fn wait_until(happened: impl Fn() -> bool, longest: Duration, every: Duration) -> bool {
    let start = Instant::now();
    loop {
        if happened() {
            return true;
        }
        if start.elapsed() >= longest {
            return false;
        }
        std::thread::sleep(every);
    }
}

fn ask_winget(package: &Package, mode: &str) -> Result<Answer, String> {
    let json = run_script(winget::PRELUDE, UNINSTALL, package, mode)?;
    serde_json::from_str(json.trim()).map_err(|error| format!("Unexpected answer from winget: {error}"))
}

fn is_listed(package: &Package) -> Result<bool, String> {
    let answer = run_script(winget::PRELUDE, IS_LISTED, package, "")?;
    Ok(answer.trim() == "True")
}

/// `prelude` loads winget's module; the tests put made-up commands in its place.
fn run_script(prelude: &str, script: &str, package: &Package, mode: &str) -> Result<String, String> {
    let env = [
        ("WINORCHARD_ID", package.id.as_str()),
        ("WINORCHARD_SOURCE", package.source.as_str()),
        ("WINORCHARD_MODE", mode),
    ];
    powershell::run(&format!("{prelude}{FIND_APP}{REAL_EXIT}{script}"), &env)
}

#[cfg(test)]
mod tests {
    use super::entries::Place;
    use super::entries::tests::entry;
    use super::*;

    fn app(id: &str) -> Package {
        Package {
            name: "Orchard".into(),
            id: id.into(),
            version: "1.0".into(),
            available: None,
            source: String::new(),
        }
    }

    /// Runs the real script on made-up apps: nothing here can reach winget or a real uninstaller.
    fn pretend(uninstaller: &str, package: &Package) -> Answer {
        let made_up = format!(
            "$ErrorActionPreference='Stop';$script:apps=@('Orchard.Other','ARP\\User\\X64\\Orchard','Twice','Twice');\
             function Get-WinGetPackage{{$script:apps | ForEach-Object{{[pscustomobject]@{{Id=$_;Source=$null}}}}}};\
             function Uninstall-WinGetPackage($PSCatalogPackage,$Mode){{{uninstaller}}};"
        );
        let json = run_script(&made_up, UNINSTALL, package, "Silent").unwrap();
        serde_json::from_str(json.trim()).unwrap()
    }

    #[test]
    fn the_app_with_exactly_that_id_goes() {
        let answer = pretend(
            "if($Mode -ne 'Silent'){throw 'mode'};$script:apps=@($script:apps | Where-Object {$_ -ne $PSCatalogPackage.Id});\
             [pscustomobject]@{Status='Ok';UninstallerErrorCode=0;ExtendedErrorCode=$null}",
            &app(r"ARP\User\X64\Orchard"),
        );
        assert_eq!((answer.status.as_str(), answer.listed), ("Ok", false));
        assert_eq!(answer.next(), Next::Done { restart_needed: false });
    }

    #[test]
    fn an_uninstaller_that_ends_early_is_waited_for_and_an_error_is_read() {
        let early = pretend("[pscustomobject]@{Status='Ok'}", &app("Orchard.Other"));
        assert_eq!(early.next(), Next::Wait { restart_needed: false });
        let failed = pretend(
            "[pscustomobject]@{Status='UninstallError';UninstallerErrorCode=1602;ExtendedErrorCode=[Exception]::new('x')}",
            &app("Orchard.Other"),
        );
        assert_eq!(failed.exit, Some(1602));
        assert!(matches!(failed.next(), Next::Failed(text) if text.starts_with("The uninstaller was cancelled.")));
        let thrown = pretend("throw 'Something odd'", &app("Orchard.Other"));
        assert!(matches!(thrown.next(), Next::Failed(text) if text.starts_with("Something odd")));
    }

    /// winget sometimes fails while it is busy: that says nothing about the uninstaller.
    #[test]
    fn an_uninstall_counts_also_when_winget_cant_list_the_apps_afterwards() {
        let busy_afterwards = |status: &str| {
            let uninstaller = format!(
                "function script:Get-WinGetPackage{{throw 'busy'}};[pscustomobject]@{{Status='{status}';UninstallerErrorCode=0}}"
            );
            pretend(&uninstaller, &app("Orchard.Other")).next()
        };
        assert_eq!(busy_afterwards("Ok"), Next::Wait { restart_needed: false });
        assert!(matches!(busy_afterwards("UninstallError"), Next::Failed(_)));
    }

    #[test]
    fn missing_rights_are_read_from_the_event_log() {
        let refused = |event: &str| {
            let uninstaller = format!(
                "function script:Get-WinEvent{{{event}}};\
                 [pscustomobject]@{{Status='UninstallError';UninstallerErrorCode=1603;ExtendedErrorCode=[Exception]::new('x')}}"
            );
            pretend(&uninstaller, &app("Orchard.Other"))
        };
        assert_eq!(refused("[pscustomobject]@{Id=11730}").next(), Next::AskForRights);
        assert_eq!(refused("").exit, Some(1603));
    }

    #[test]
    fn an_app_that_is_gone_or_there_twice_is_never_uninstalled() {
        let never = "throw 'must not run'";
        assert_eq!(pretend(never, &app("Orchard")).status, "NotListed");
        assert_eq!(pretend(never, &app("Twice")).status, "Several");
    }

    #[test]
    fn what_winorchard_runs_on_is_not_offered() {
        let needed = [
            "Microsoft.AppInstaller",
            "Microsoft.PowerShell",
            r"MSIX\Microsoft.DesktopAppInstaller_1.0_x64__8wekyb3d8bbwe",
            r"ARP\User\X64\WinOrchard",
            "Microsoft.EdgeWebView2Runtime",
        ];
        for id in needed {
            assert_eq!(offer(id, None), Offer::NeededHere, "{id}");
        }
        assert_eq!(offer("Microsoft.PowerToys", None), Offer::Yes);
        assert_eq!(offer("WinOrchard.Sample.Editor", None), Offer::Yes);
        let mut fixed = entry(Place::Machine64, "a", "A");
        fixed.no_remove = true;
        assert_eq!(offer("A.A", Some(&fixed)), Offer::Refused);
        let security = r"MSIX\Microsoft.SecHealthUI_1.0_x64__8wekyb3d8bbwe";
        assert_eq!(offer(security, None), Offer::Refused);
    }

    #[test]
    fn only_an_msi_for_everyone_shows_its_window_from_the_start() {
        let mut msi = entry(Place::Machine64, "{1}", "A");
        msi.windows_installer = true;
        assert!(asks_with_a_window(&msi) && !msi.opens_window());
        assert!(!asks_with_a_window(&Entry {
            own_account: true,
            ..msi.clone()
        }));
        assert!(!asks_with_a_window(&entry(Place::Machine64, "b", "B")));
        assert_eq!(longest_wait("A.A", Some(&msi)), WAIT_SILENT);
        assert_eq!(longest_wait("A.A", None), WAIT_WITH_WINDOW);
        assert_eq!(longest_wait(r"MSIX\A_1.0", None), Duration::ZERO);
    }

    /// Another app's entry goes at the second look, the app's own at the fourth.
    #[test]
    fn another_apps_entry_doesnt_end_the_wait() {
        let (looks, asked) = (Cell::new(0), Cell::new(0));
        let missing = || {
            looks.set(looks.get() + 1);
            [0, 0, 1, 1, 2][looks.get().min(4)]
        };
        let is_listed = || {
            asked.set(asked.get() + 1);
            Ok(looks.get() < 4)
        };
        let every = Duration::from_millis(1);
        assert_eq!(
            wait_until_gone(missing, is_listed, Duration::from_secs(5), every),
            Ok(true)
        );
        assert_eq!(asked.get(), 2, "winget is slow: only when one more is gone");
    }

    /// winget sometimes fails while it is busy: waiting for the time to be up would hold up the queue.
    #[test]
    fn winget_is_asked_again_soon_when_it_gave_no_answer() {
        let asked = Cell::new(0);
        let busy_once = || {
            asked.set(asked.get() + 1);
            if asked.get() == 1 {
                Err("busy".into())
            } else {
                Ok(false)
            }
        };
        let (longest, start) = (Duration::from_secs(5), Instant::now());
        assert_eq!(
            wait_until_gone(|| 1, busy_once, longest, Duration::from_millis(1)),
            Ok(true)
        );
        assert!(start.elapsed() < longest);
        let always_busy = || Err("busy".to_string());
        assert_eq!(
            wait_until_gone(|| 1, always_busy, Duration::ZERO, LOOK_EVERY),
            Err("busy".into())
        );
    }

    #[test]
    fn winget_is_asked_once_more_when_the_time_is_up() {
        let asked = Cell::new(0);
        let late = || {
            asked.set(asked.get() + 1);
            Ok(asked.get() < 2)
        };
        let no_time = Duration::ZERO;
        assert_eq!(wait_until_gone(|| 1, late, no_time, LOOK_EVERY), Ok(true));
        assert_eq!(wait_until_gone(|| 1, || Ok(true), no_time, LOOK_EVERY), Ok(false));
        assert_eq!(
            wait_until_gone(|| 0, || Ok(false), no_time, LOOK_EVERY),
            Ok(false),
            "nothing went"
        );
    }

    #[test]
    fn the_wait_ends_when_an_entry_is_gone_or_the_time_is_up() {
        let (a, b) = (entry(Place::User, "a", "A"), entry(Place::Machine64, "a", "A"));
        assert_eq!(count_missing(&[a.clone(), b.clone()], std::slice::from_ref(&b)), 1);
        assert_eq!(count_missing(std::slice::from_ref(&b), &[a, b.clone()]), 0);
        let looks = Cell::new(0);
        let third_time = || {
            looks.set(looks.get() + 1);
            looks.get() == 3
        };
        assert!(wait_until(third_time, Duration::from_secs(5), Duration::from_millis(1)));
        assert_eq!(looks.get(), 3);
        assert!(!wait_until(|| false, Duration::ZERO, LOOK_EVERY));
    }
}
