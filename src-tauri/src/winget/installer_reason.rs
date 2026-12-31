//! Why an installer failed, in its own words. Windows Installer (.msi) writes that to Windows' event log, while winget
//! only passes on 1603, its number for every failure. Windows only. The queue asks after a failure (`queue/mod.rs`),
//! never before.

use std::time::Duration;

use crate::powershell;

/// Windows Installer's errors are all in there; "Installation failed." itself isn't one.
const NEWEST_ERROR: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
    $since=(Get-Date).AddSeconds(-[int]$env:WINORCHARD_SECONDS);\
    $errors=@{LogName='Application';ProviderName='MsiInstaller';Level=2;StartTime=$since};\
    $event=Get-WinEvent -FilterHashtable $errors -MaxEvents 1 -ErrorAction SilentlyContinue;\
    if($event){[string]$event.Properties[0].Value}else{''}";
/// Enough for a few sentences; some errors go on with the installer's inner workings.
const MAX_CHARS: usize = 300;

/// `lasted`: how long the installer ran. An older error is another app's.
pub fn find(lasted: Duration) -> Option<String> {
    read(NEWEST_ERROR, lasted)
}

fn read(script: &str, lasted: Duration) -> Option<String> {
    let seconds = (lasted.as_secs() + 1).to_string();
    let event = powershell::run(script, &[("WINORCHARD_SECONDS", &seconds)]).ok()?;
    reason_in(&event)
}

/// An event reads "Product: Name -- Reason". The name stays: while an app downloads, another one's installer may fail.
fn reason_in(event: &str) -> Option<String> {
    let (product, reason) = event.split_once(" -- ")?;
    if reason.trim().is_empty() {
        return None;
    }
    let name = product.split_once(": ").map_or(product, |(_, name)| name);
    let reason = format!("{name}: {reason}");
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if reason.chars().count() <= MAX_CHARS {
        return Some(reason);
    }
    let start: String = reason.chars().take(MAX_CHARS).collect();
    Some(format!("{start}…"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the real script on a made-up event log.
    #[test]
    fn the_newest_error_since_the_installer_started_is_its_reason() {
        let log = "function Get-WinEvent($FilterHashtable,$MaxEvents,$ErrorAction){\
            $age=((Get-Date)-$FilterHashtable.StartTime).TotalSeconds;\
            if($age -lt 6 -or $age -gt 30){return};\
            [pscustomobject]@{Properties=@([pscustomobject]@{Value=\"Product: Orchard -- Choose Everyone`r`nto update it.\"})}};";
        let script = format!("{log}{NEWEST_ERROR}");
        let found = |seconds| read(&script, Duration::from_secs(seconds));
        assert_eq!(found(5).as_deref(), Some("Orchard: Choose Everyone to update it."));
        assert_eq!(found(0), None);
    }

    #[test]
    fn an_event_without_a_reason_gives_none_and_a_long_one_is_cut() {
        assert_eq!(reason_in(""), None);
        assert_eq!(reason_in("Product: Orchard -- "), None);
        assert_eq!(reason_in("Something else"), None);
        let long = reason_in(&format!("Product: Orchard -- {}", "é".repeat(400))).unwrap();
        assert_eq!(long.chars().count(), MAX_CHARS + 1);
    }
}
