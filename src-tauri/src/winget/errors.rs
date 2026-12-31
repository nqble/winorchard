//! Turns winget's status names and error codes into something a person can act on.
//! The code itself is kept at the end of the message, so it can still be searched for. What a code means:
//! `winget error <code>`.

/// The installer doesn't run with administrator rights.
const REFUSES_ADMINISTRATOR: &str = "0x8A150056";

pub fn refuses_administrator(code: Option<&str>) -> bool {
    code.is_some_and(|code| code.eq_ignore_ascii_case(REFUSES_ADMINISTRATOR))
}

/// The app is installed, and Windows has to restart to finish. winget calls the second of these a failure.
pub fn finishes_with_restart(code: Option<&str>, exit: Option<u32>) -> bool {
    /// Windows Installer's "restart needed" and "restart started", which other installers use too.
    const RESTART_EXITS: [u32; 2] = [3010, 1641];
    /// winget's own codes for the same two.
    const RESTART_CODES: [&str; 2] = ["0x8A150109", "0x8A15010B"];
    exit.is_some_and(|exit| RESTART_EXITS.contains(&exit))
        || code.is_some_and(|code| RESTART_CODES.iter().any(|known| known.eq_ignore_ascii_case(code)))
}

/// The installer failed in a way that open files may explain: its own error, or winget's "in use".
pub fn may_be_in_use(code: Option<&str>) -> bool {
    const CODES: &[&str] = &[
        "0x8A150006", // the installer's own error
        "0x8A150049", // the same, for an .msi
        "0x8A150101", // the app is in use
        "0x8A150103", // its files are
        "0x8A150111", // so is a part it needs
        "0x80073D02", // Microsoft Store apps
    ];
    code.is_some_and(|code| CODES.iter().any(|known| known.eq_ignore_ascii_case(code)))
}

/// Names the programs to close, and keeps the codes at the end of `message`. The window translates this sentence
/// (`ui/i18n/language.ts`), so it has to change there too.
pub fn blame(message: &str, programs: &[String]) -> String {
    let codes = codes_of(message);
    let names = programs.join(", ");
    format!("The installer failed, and this app is in use by {names}. Close {names} and try again.{codes}")
}

/// Quotes the installer's own reason in the place of ours, and keeps the codes. Translated like `blame`.
pub fn quote(message: &str, reason: &str) -> String {
    format!("The installer says: “{reason}”{}", codes_of(message))
}

/// What `with_codes` put at the end.
fn codes_of(message: &str) -> &str {
    message.rfind(" (0x").map_or("", |start| &message[start..])
}

/// A short explanation, with winget's code after it, and the installer's own exit code (`exit`) if it had one.
pub fn explain(status: &str, code: Option<&str>, exit: Option<u32>, detail: Option<&str>) -> String {
    let code = code.filter(|c| !c.is_empty() && *c != "0x00000000");
    let text = code
        .and_then(explain_code)
        .map(str::to_string)
        .unwrap_or_else(|| explain_status(status, detail));
    with_codes(&text, code, exit)
}

/// The window keeps these at the end when it translates `text`.
pub fn with_codes(text: &str, code: Option<&str>, exit: Option<u32>) -> String {
    match (code, exit.filter(|exit| *exit != 0)) {
        (Some(code), Some(exit)) => format!("{text} ({code}, exit code {exit})"),
        (Some(code), None) => format!("{text} ({code})"),
        (None, _) => text.to_owned(),
    }
}

fn explain_code(code: &str) -> Option<&'static str> {
    let text = match code.to_ascii_uppercase().as_str() {
        "0X8A15005F" => {
            "winget can't update this app silently: it needs an install folder chosen. The app most likely updates itself."
        }
        "0X80072EFD" | "0X80072EE7" | "0X80072EE2" | "0X80072F8F" => {
            "Couldn't connect to the download server. A firewall, VPN or proxy may be blocking Windows' download or install service."
        }
        "0X80190193" => {
            "The server refused the download (403). It may block your network or VPN; try again later or in the browser."
        }
        "0X80190194" => "winget's download link is out of date (404). Try again in a day or two.",
        "0X8A150011" => "The downloaded installer didn't match winget's record, so it wasn't run. Try again later.",
        "0X8A150101" | "0X8A150103" | "0X8A150111" | "0X80073D02" => "The app is in use. Close it and try again.",
        "0X8A150102" => "Another installation is running. Try again when it has finished.",
        "0X8A150105" => "The drive is full. Make space and try again.",
        "0X8A150109" | "0X8A15010B" => "Restart Windows to finish.",
        "0X8A15010A" => "Restart Windows, then try again.",
        "0X8A150056" => "This app can't be installed as administrator. Open WinOrchard normally and try again.",
        "0X80073CF3" => "Another version of the app, or a part it needs, is in the way.",
        "0X8A15010C" | "0X800704C7" => "The installer was cancelled.",
        "0X80070005" => "The installer needs administrator rights.",
        _ => return None,
    };
    Some(text)
}

fn explain_status(status: &str, detail: Option<&str>) -> String {
    let text = match status {
        "DownloadError" => "The installer couldn't be downloaded.",
        "InstallError" => "The installer reported an error.",
        "CatalogError" => "winget couldn't read this app's catalog entry.",
        "NoApplicableInstallers" | "NoApplicableUpgrade" => "winget has no installer for this PC.",
        "BlockedByPolicy" => "Blocked by a Windows policy.",
        _ => {
            let detail = detail.map(str::trim).unwrap_or_default();
            return if detail.is_empty() {
                format!("winget reported: {status}")
            } else {
                detail.to_string()
            };
        }
    };
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_code_wins_over_the_status_and_is_kept_in_brackets() {
        let message = explain("DownloadError", Some("0x80072EFD"), None, None);
        assert!(message.starts_with("Couldn't connect"));
        assert!(message.ends_with("(0x80072EFD)"));
    }

    #[test]
    fn an_unknown_code_falls_back_to_the_status() {
        assert_eq!(
            explain("InstallError", Some("0x12345678"), None, None),
            "The installer reported an error. (0x12345678)"
        );
    }

    /// What `winget error <code>` says about each of them.
    #[test]
    fn each_code_is_explained_as_winget_means_it() {
        let text = |code| explain("InstallError", Some(code), None, None);
        for in_use in ["0x8A150101", "0x8A150103", "0x8A150111", "0x80073D02"] {
            assert!(text(in_use).starts_with("The app is in use."), "{}", text(in_use));
        }
        for restart in ["0x8A150109", "0x8A15010B"] {
            assert!(
                text(restart).starts_with("Restart Windows to finish."),
                "{}",
                text(restart)
            );
        }
        assert!(text("0x8A15010A").starts_with("Restart Windows, then try again."));
        assert!(text("0x8A150102").starts_with("Another installation is running."));
        assert!(text("0x8A150105").starts_with("The drive is full."));
        assert!(text("0x8A15010C").starts_with("The installer was cancelled."));
        for not_in_use in ["0x8A150056", "0x80073CF3"] {
            assert!(!text(not_in_use).contains("in use"), "{}", text(not_in_use));
        }
    }

    #[test]
    fn the_installers_own_reason_stands_in_front_of_the_codes() {
        assert_eq!(
            quote(
                "The installer reported an error. (0x8A150049, exit code 1603)",
                "Choose Everyone."
            ),
            "The installer says: “Choose Everyone.” (0x8A150049, exit code 1603)"
        );
    }

    #[test]
    fn the_programs_to_close_are_named_in_front_of_the_codes() {
        let message = "The installer reported an error. (0x8A150006, exit code 6)";
        assert_eq!(
            blame(message, &["Chat".into(), "Notes".into()]),
            "The installer failed, and this app is in use by Chat, Notes. Close Chat, Notes and try again. \
             (0x8A150006, exit code 6)"
        );
        assert!(may_be_in_use(Some("0x8a150006")));
        assert!(
            !may_be_in_use(Some("0x80190193")),
            "a refused download has nothing to do with it"
        );
        assert!(!may_be_in_use(None));
    }

    #[test]
    fn the_installers_own_exit_code_is_kept() {
        assert_eq!(
            explain("InstallError", Some("0x8A150049"), Some(1603), None),
            "The installer reported an error. (0x8A150049, exit code 1603)"
        );
        assert_eq!(
            explain("InstallError", Some("0x8A150049"), Some(0), None),
            "The installer reported an error. (0x8A150049)"
        );
    }

    #[test]
    fn a_zero_code_is_not_shown() {
        assert_eq!(
            explain("CatalogError", Some("0x00000000"), None, None),
            "winget couldn't read this app's catalog entry."
        );
    }

    #[test]
    fn an_unknown_status_uses_wingets_own_detail() {
        assert_eq!(
            explain("Weird", None, None, Some(" Something broke ")),
            "Something broke"
        );
        assert_eq!(explain("Weird", None, None, None), "winget reported: Weird");
    }
}
