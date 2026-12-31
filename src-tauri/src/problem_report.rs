//! The text of "Report a problem": versions and the newest problems from the log, for a GitHub issue. In English, for
//! whoever reads the issue. The person sees and can change it first (ui/settings/ProblemReport.tsx); nothing is sent
//! from here. The account's and PC's names are hidden.

use serde::Deserialize;

use crate::{app_info, debug, powershell};

const PROBLEMS_SHOWN: usize = 15;
/// Shorter names are left alone: hiding every "al" would make the text unreadable.
const MIN_NAME_CHARS: usize = 3;
/// What ends a folder's name: characters Windows doesn't allow in one.
const ENDS_FOLDER_NAME: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\n'];

/// Each answer is empty when that part is missing.
const VERSIONS_SCRIPT: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
    $w=try{[string](winget --version)}catch{''};\
    $m=Get-Module -ListAvailable Microsoft.WinGet.Client | Sort-Object Version -Descending | Select-Object -First 1;\
    [pscustomobject]@{Winget=$w;Module=[string]$m.Version;PowerShell=[string]$PSVersionTable.PSVersion} | ConvertTo-Json -Compress";

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Versions {
    winget: String,
    module: String,
    power_shell: String,
}

/// Takes a second or two (it starts PowerShell): call it from a worker thread.
pub fn write(released: bool, sample: bool) -> String {
    let versions = powershell::run(VERSIONS_SCRIPT, &[])
        .ok()
        .and_then(|json| serde_json::from_str(json.trim()).ok())
        .unwrap_or_default();
    let web_view = tauri::webview_version().unwrap_or_default();
    let text = layout(
        released,
        sample,
        &windows_version(),
        &versions,
        &web_view,
        &debug::recent_problems(PROBLEMS_SHOWN),
    );
    hide_own_names(&text)
}

/// Hides this account's and this PC's name, and logins in web addresses.
pub fn hide_own_names(text: &str) -> String {
    let name = |variable| std::env::var(variable).unwrap_or_default();
    hide_names(
        &hide_logins(text),
        &[(&name("USERNAME"), "<you>"), (&name("COMPUTERNAME"), "<pc>")],
    )
}

/// `https://name:token@host` → `https://<login>@host`: some tools, such as cargo, print the address they use whole.
fn hide_logins(text: &str) -> String {
    let mut parts = text.split("://");
    let mut hidden = parts.next().unwrap_or_default().to_string();
    for part in parts {
        hidden.push_str("://");
        match login_end(part) {
            Some(end) => hidden.extend(["<login>", &part[end..]]),
            None => hidden.push_str(part),
        }
    }
    hidden
}

/// Where the login at the start of `address` ends, if it has one.
fn login_end(address: &str) -> Option<usize> {
    let up_to = |text: &str, end: fn(char) -> bool| text.find(end).unwrap_or(text.len());
    let word = &address[..up_to(address, |c| c.is_whitespace() || "\"`<>".contains(c))];
    let host = &word[..up_to(word, |c| "/\\?#".contains(c))];
    // A token with one of those four in it, or an address cut off before its @: what follows the colon is no port.
    let no_port = |(_, port): (&str, &str)| {
        port.trim_start_matches(|c: char| c.is_ascii_digit())
            .contains(char::is_alphanumeric)
    };
    let broken = !host.starts_with('[') && host.split_once(':').is_some_and(no_port);
    host.rfind('@')
        .or_else(|| broken.then(|| word.rfind('@').unwrap_or(word.len())))
}

fn layout(
    released: bool,
    sample: bool,
    windows: &str,
    versions: &Versions,
    web_view: &str,
    problems: &[String],
) -> String {
    let or_missing = |version: &str| if version.is_empty() { "not found" } else { version }.to_string();
    let build = if released { "released" } else { "local build" };
    let mut lines = vec![
        "### What happened".to_string(),
        String::new(),
        String::new(),
        String::new(),
        "### Versions".to_string(),
        String::new(),
        format!("- WinOrchard {} ({build})", app_info::VERSION),
        format!("- {windows}"),
        format!("- winget: {}", or_missing(&versions.winget)),
        format!("- Microsoft.WinGet.Client: {}", or_missing(&versions.module)),
        format!("- PowerShell: {}", or_missing(&versions.power_shell)),
        format!("- WebView2: {}", or_missing(web_view)),
    ];
    if sample {
        lines.push("- Sample data is on".into());
    }
    lines.extend([String::new(), "### Recent problems".into(), String::new()]);
    if problems.is_empty() {
        lines.push("None".into());
    } else {
        lines.push("```text".into());
        lines.extend(problems.iter().map(|problem| problem.replace("```", "~~~")));
        lines.push("```".into());
    }
    lines.join("\n") + "\n"
}

/// Like "Windows 11 25H2 (26200.1234)". Windows 11 still calls itself Windows 10 here; its builds start at 22000.
fn windows_version() -> String {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    const FIRST_WINDOWS_11_BUILD: u32 = 22_000;

    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
    else {
        return "Windows".into();
    };
    let build: String = key.get_value("CurrentBuild").unwrap_or_default();
    let revision: u32 = key.get_value("UBR").unwrap_or_default();
    let release: String = key.get_value("DisplayVersion").unwrap_or_default();
    let is_11 = build
        .parse::<u32>()
        .is_ok_and(|number| number >= FIRST_WINDOWS_11_BUILD);
    let name = if is_11 { "Windows 11" } else { "Windows 10" };
    format!("{name} {release} ({build}.{revision})")
}

/// Hides the account's folder in every path under `\Users\` (it can differ from the account's name, and hold
/// spaces), then the given names wherever they stand as a word of their own.
fn hide_names(text: &str, names: &[(&str, &str)]) -> String {
    let mut hidden = hide_home_folders(text);
    for (name, instead) in names {
        if name.chars().count() >= MIN_NAME_CHARS {
            hidden = replace_word(&hidden, name, instead);
        }
    }
    hidden
}

fn hide_home_folders(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    let mut rest = text;
    // ASCII lower case keeps every byte in its place, so a position found there fits the original too.
    while let Some(found) = rest.to_ascii_lowercase().find("users") {
        let (before, from_name) = rest.split_at(found + "users".len());
        hidden.push_str(before);
        let folder = from_name.trim_start_matches(['\\', '/']);
        hidden.push_str(&from_name[..from_name.len() - folder.len()]);
        if folder.len() == from_name.len() {
            rest = from_name;
            continue;
        }
        hidden.push_str("<you>");
        rest = &folder[folder.find(ENDS_FOLDER_NAME).unwrap_or(folder.len())..];
    }
    hidden + rest
}

/// Replaces `word`, in any mix of capitals, where no letter or digit touches it.
fn replace_word(text: &str, word: &str, instead: &str) -> String {
    let same = |a: &char, b: &char| a.to_lowercase().eq(b.to_lowercase());
    let text: Vec<char> = text.chars().collect();
    let word: Vec<char> = word.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let end = at + word.len();
        let matches = end <= text.len() && text[at..end].iter().zip(&word).all(|(a, b)| same(a, b));
        let starts = at == 0 || !text[at - 1].is_alphanumeric();
        let ends = text.get(end).is_none_or(|next| !next.is_alphanumeric());
        if matches && starts && ends {
            result.push_str(instead);
            at = end;
        } else {
            result.push(text[at]);
            at += 1;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_in_addresses_are_hidden() {
        for (text, shown) in [
            (
                "Updating `http://sam:t0k@en@host:9/x.git`",
                "Updating `http://<login>@host:9/x.git`",
            ),
            ("a://token@b c@d ssh://git@e", "a://<login>@b c@d ssh://<login>@e"),
            ("https://host/@scope/pkg?by=a@b", "https://host/@scope/pkg?by=a@b"),
            ("mail sam@host, https://", "mail sam@host, https://"),
            // cargo prints the first as it is; the next three are mistyped, the last is cut off.
            ("http://sam:t0k'en@host/x", "http://<login>@host/x"),
            ("'http://sam:t0k/en@host/x'", "'http://<login>@host/x'"),
            (
                "http://sam:t0k#en@host http://sam:1t?en@host",
                "http://<login>@host http://<login>@host",
            ),
            (r"http://sam:t0k\en@host", "http://<login>@host"),
            ("no answer from http://sam:t0k…", "no answer from http://<login>"),
            (
                "(http://host:8080), http://[::1]:80/@a",
                "(http://host:8080), http://[::1]:80/@a",
            ),
            (
                "http://host: refused, file://C:/a@b",
                "http://host: refused, file://C:/a@b",
            ),
        ] {
            assert_eq!(hide_logins(text), shown);
        }
        assert_eq!(hide_own_names("a://b@c"), "a://<login>@c");
    }

    #[test]
    fn a_home_folder_is_hidden_even_with_spaces_in_it() {
        let hide = |text| hide_names(text, &[]);
        assert_eq!(
            hide(r"No file C:\Users\Sam O'Neil Doe\AppData\x.exe"),
            r"No file C:\Users\<you>\AppData\x.exe"
        );
        assert_eq!(hide(r"c:\\USERS\\SAMONE~1\\Temp"), r"c:\\USERS\\<you>\\Temp");
        assert_eq!(hide("C:/Users/Sam Doe"), "C:/Users/<you>");
        assert_eq!(hide("Two users are signed in"), "Two users are signed in");
    }

    #[test]
    fn names_are_hidden_as_whole_words_in_any_capitals() {
        let names = [("Sam Doe", "<you>"), ("DESK-1", "<pc>"), ("al", "<you>")];
        assert_eq!(
            hide_names(r"desk-1\sam doe: SamDoe.Editor, all", &names),
            r"<pc>\<you>: SamDoe.Editor, all"
        );
        assert_eq!(hide_names("É: élodie", &[("ÉLODIE", "<you>")]), "É: <you>");
    }

    #[test]
    fn the_report_says_what_is_missing_and_lists_the_problems() {
        let versions = Versions {
            winget: "v1.12".into(),
            ..Versions::default()
        };
        let problems = ["2026-12-22 00:00:00.000Z  FAILED: x".to_string()];
        let text = layout(true, false, "Windows 11", &versions, "143", &problems);
        assert!(text.starts_with("### What happened\n"));
        assert!(text.contains("(released)\n- Windows 11\n- winget: v1.12\n- Microsoft.WinGet.Client: not found\n"));
        assert!(text.contains("```text\n2026-12-22 00:00:00.000Z  FAILED: x\n```"));
        assert!(!text.contains("Sample"));
        assert!(
            layout(false, true, "", &versions, "", &[])
                .ends_with("- Sample data is on\n\n### Recent problems\n\nNone\n")
        );
    }
}
