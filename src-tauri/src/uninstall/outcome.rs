//! What an uninstaller's answer means. winget passes on the exit code, but calls everything except 0 a failure, and 0 a
//! success even when the person cancelled; so `mod.rs` also looks whether the app is still there.

use serde::Deserialize;

use crate::winget::{Outcome, errors};

/// Windows Installer's "this product isn't installed".
const NOT_INSTALLED: u32 = 1605;
/// The installation service or Windows wants administrator rights, and a silent uninstaller can't ask for them.
const NEEDS_ADMINISTRATOR: [u32; 2] = [1730, 1925];
/// "Cancelled": Windows Installer's own, and Windows' for a No to the administrator prompt.
const CANCELLED: [u32; 2] = [1602, 1223];

/// The script's own words, next to winget's status names.
const NOT_LISTED: &str = "NotListed";
const SEVERAL: &str = "Several";

/// What the script in `mod.rs` prints.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Answer {
    pub status: String,
    pub code: Option<String>,
    /// The uninstaller's own exit code; 0 when it had none.
    pub exit: Option<u32>,
    pub detail: Option<String>,
    /// Whether winget still lists the app afterwards.
    pub listed: bool,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Done {
        restart_needed: bool,
    },
    Failed(String),
    /// The uninstaller ended, but may have left a copy of itself working.
    Wait {
        restart_needed: bool,
    },
    /// Once more, with the small window that lets Windows ask for administrator rights.
    AskForRights,
}

impl Answer {
    pub fn next(&self) -> Next {
        let code = self.code.as_deref().filter(|code| !code.is_empty());
        let exit = self.exit.unwrap_or_default();
        let restart_needed = errors::finishes_with_restart(code, self.exit);
        if self.status == NOT_LISTED || (!self.listed && self.status != SEVERAL) {
            return Next::Done { restart_needed };
        }
        if NEEDS_ADMINISTRATOR.contains(&exit) {
            return Next::AskForRights;
        }
        if restart_needed {
            return Next::Done { restart_needed };
        }
        if self.status == "Ok" || exit == NOT_INSTALLED {
            return Next::Wait { restart_needed };
        }
        let text = self.explain(code, exit);
        Next::Failed(errors::with_codes(&text, code, self.exit))
    }

    /// In place of the failure when the uninstaller's file isn't there: winget only passes on Windows' number for it.
    pub fn uninstaller_is_gone(&self) -> String {
        let code = self.code.as_deref().filter(|code| !code.is_empty());
        let text = "Its uninstaller is gone. Install the app again, then uninstall it.";
        errors::with_codes(text, code, self.exit)
    }

    fn explain(&self, code: Option<&str>, exit: u32) -> String {
        let code = code.unwrap_or_default().to_ascii_uppercase();
        let text = match code.as_str() {
            _ if self.status == SEVERAL => "More than one version is installed. Uninstall it in Windows Settings.",
            _ if CANCELLED.contains(&exit) => "The uninstaller was cancelled.",
            "0X800704C7" => "The uninstaller was cancelled.",
            "0X8A150016" => "More than one version is installed. Uninstall it in Windows Settings.",
            "0X8A15002F" => "Windows has no uninstaller for this app.",
            _ if NEEDS_ADMINISTRATOR.contains(&exit) => "The uninstaller needs administrator rights.",
            _ if exit != 0 || self.status == "UninstallError" => "The uninstaller reported an error.",
            _ => {
                let detail = self.detail.as_deref().map(str::trim).unwrap_or_default();
                return if detail.is_empty() {
                    "The uninstaller reported an error.".into()
                } else {
                    detail.into()
                };
            }
        };
        text.into()
    }

    /// When asking for administrator rights is no longer an option.
    pub fn failure(&self) -> String {
        let code = self.code.as_deref().filter(|code| !code.is_empty());
        let text = self.explain(code, self.exit.unwrap_or_default());
        errors::with_codes(&text, code, self.exit)
    }
}

pub fn done(restart_needed: bool) -> Outcome {
    Outcome {
        success: true,
        message: String::new(),
        restart_needed,
        code: None,
    }
}

pub fn failed(message: String) -> Outcome {
    Outcome {
        success: false,
        message,
        restart_needed: false,
        code: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: &str, code: &str, exit: u32, listed: bool) -> Answer {
        Answer {
            status: status.into(),
            code: Some(code.into()),
            exit: Some(exit),
            detail: None,
            listed,
        }
    }

    #[test]
    fn an_app_that_is_gone_is_done_whatever_the_uninstaller_said() {
        let done = Next::Done { restart_needed: false };
        assert_eq!(answer("Ok", "", 0, false).next(), done);
        assert_eq!(answer("UninstallError", "0x8A150030", 1, false).next(), done);
        assert_eq!(answer("NotListed", "", 0, false).next(), done);
    }

    #[test]
    fn one_that_is_still_there_is_waited_for() {
        let wait = Next::Wait { restart_needed: false };
        assert_eq!(answer("Ok", "", 0, true).next(), wait);
        assert_eq!(answer("UninstallError", "0x8A150030", 1605, true).next(), wait);
    }

    #[test]
    fn a_needed_restart_finishes_the_job() {
        for exit in [3010, 1641] {
            let next = answer("UninstallError", "0x8A150030", exit, true).next();
            assert_eq!(next, Next::Done { restart_needed: true });
        }
    }

    #[test]
    fn failures_say_what_happened_and_keep_the_codes() {
        let text = |status, code, exit| match answer(status, code, exit, true).next() {
            Next::Failed(text) => text,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            text("UninstallError", "0x8A150030", 1602),
            "The uninstaller was cancelled. (0x8A150030, exit code 1602)"
        );
        assert!(text("UninstallError", "0x8A150030", 5).starts_with("The uninstaller reported an error."));
        assert!(text("InternalError", "0x8A15002F", 0).starts_with("Windows has no uninstaller"));
        assert!(text("Several", "", 0).starts_with("More than one version"));
    }

    #[test]
    fn missing_rights_are_asked_for_once() {
        let refused = answer("UninstallError", "0x8A150030", 1730, true);
        assert_eq!(refused.next(), Next::AskForRights);
        assert!(
            refused
                .failure()
                .starts_with("The uninstaller needs administrator rights.")
        );
    }
}
