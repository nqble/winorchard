//! Reading Topgrade's own output: which steps this Topgrade version knows (`--help`), and which ones a dry run found
//! on this PC, with their state. Pure text parsing, so it's tested without running Topgrade.

use std::collections::BTreeSet;

use serde::Serialize;
use specta::Type;

use super::words::{self, Verdict};

/// Steps WinOrchard never runs: Topgrade updating itself, the user's own commands, Windows Update (WinOrchard doesn't
/// change Windows) and winget (the Updates tab does that, with the user choosing each app).
pub const NEVER_RUN: [&str; 4] = ["self_update", "custom_commands", "system", "winget"];

/// The states the Tools tab knows. Only `READY` steps can be updated (see `ui/tools/tools.ts`).
pub const READY: &str = "Ready";
pub const CHECK_FAILED: &str = "Check failed";
pub const NEEDS_TERMINAL: &str = "Needs a terminal";
const UNAVAILABLE: &str = "Unavailable";

#[derive(Debug, Clone, Serialize, Type)]
pub struct TopgradeStep {
    pub name: String,
    /// Topgrade's id for `--only`; `None` when WinOrchard can't run the step on its own.
    pub id: Option<String>,
    pub status: String,
}

/// The step ids `--help` lists after `--only <STEP>` (`[possible values: a, b, …]`).
pub fn known_ids(help: &str) -> BTreeSet<&str> {
    help.split_once("--only <STEP>")
        .and_then(|(_, rest)| rest.split_once("[possible values:"))
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(values, _)| values.split(',').map(str::trim).collect())
        .unwrap_or_default()
}

/// The steps WinOrchard may run, dealt out over so many dry runs. Dealt like cards, because neighbours such as the
/// `github_cli_…` steps are often there together. Never an empty share: without a step after `--only`, Topgrade fails.
pub fn shares<'a>(known: &BTreeSet<&'a str>, count: usize) -> Vec<Vec<&'a str>> {
    let mut shares = vec![Vec::new(); count];
    for (number, id) in known.iter().filter(|id| !NEVER_RUN.contains(id)).enumerate() {
        shares[number % count].push(*id);
    }
    shares.retain(|share| !share.is_empty());
    shares
}

/// What Topgrade updates first, in its order, because other tools need it: `cargo` builds with the Rust that `rustup`
/// brings, and `node` updates tools that come after it.
const FIRST: [&str; 12] = [
    "wsl",
    "wsl_update",
    "chocolatey",
    "scoop",
    "microsoft_store",
    "mise",
    "rustup",
    "juliaup",
    "dotnet",
    "cargo",
    "pip3",
    "node",
];

/// Puts steps from several dry runs in one order, which "Update all" follows: `FIRST`, then the others by name.
pub fn sort(steps: &mut [TopgradeStep]) {
    steps.sort_by_cached_key(|step| {
        let place = FIRST.iter().position(|first| step.id.as_deref() == Some(*first));
        (place.unwrap_or(FIRST.len()), step.name.to_lowercase())
    });
}

/// Whether Topgrade got as far as its summary, which with `--show-skipped` names every step.
pub fn has_summary(report: &str) -> bool {
    words::summary(report).is_some_and(|summary| summary.lines().any(|line| split_line(line).is_some()))
}

/// The steps in a dry run's summary that WinOrchard can show: found (OK), failing, or needing a terminal.
pub fn from_summary(report: &str, known: &BTreeSet<&str>) -> Vec<TopgradeStep> {
    let Some(summary) = words::summary(report) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut steps = Vec::new();
    for line in summary.lines() {
        let Some(step) = from_summary_line(line, known) else {
            continue;
        };
        let key = step.id.clone().unwrap_or_else(|| step.name.clone());
        if seen.insert(key) {
            steps.push(step);
        }
    }
    steps
}

/// One summary line, like `npm: OK` or `Visual Studio Code extensions: SKIPPED: dumb terminal`, as name, verdict
/// and reason.
fn split_line(line: &str) -> Option<(&str, Verdict, &str)> {
    let (name, result) = line.trim().split_once(": ")?;
    let (word, reason) = result.split_once(": ").unwrap_or((result, ""));
    Some((name, words::verdict(word)?, reason))
}

/// `None` for a tool that isn't on this PC, or a line that isn't about a step.
fn from_summary_line(line: &str, known: &BTreeSet<&str>) -> Option<TopgradeStep> {
    let (name, verdict, reason) = split_line(line)?;
    let needs_terminal = verdict == Verdict::Skipped && words::mentions_terminal(reason);
    if verdict == Verdict::Skipped && !needs_terminal {
        return None;
    }
    let id = if needs_terminal { None } else { step_id(name, known) };
    let status = if needs_terminal {
        NEEDS_TERMINAL
    } else if id.is_none() {
        UNAVAILABLE
    } else if verdict == Verdict::Failed {
        CHECK_FAILED
    } else {
        READY
    };
    Some(TopgradeStep {
        name: name.to_owned(),
        id,
        status: status.to_owned(),
    })
}

/// Display names that say something else than their step's id.
const OTHER_NAMES: [(&str, &str); 17] = [
    ("Update WSL", "wsl_update"),
    ("Windows Update", "system"),
    ("npm", "node"),
    (".NET", "dotnet"),
    ("Gems", "gem"),
    ("Git Repositories", "git_repos"),
    ("PowerShell Modules Update", "powershell"),
    ("Visual Studio Code extensions", "vscode"),
    ("Visual Studio Code Insiders extensions", "vscode_insiders"),
    ("go-global-update", "go"),
    ("gup", "go"),
    ("apm", "atom"),
    ("ClamAV Databases", "clam_av_db"),
    ("Neovim", "vim"),
    ("The Ultimate vimrc", "vim"),
    ("voom", "vim"),
    ("Vite+", "vite_plus"),
];

/// What some names add to their step's id: "JetBrains Rider Plugins" is `jetbrains_rider`.
const ADDED_WORDS: [&str; 5] = ["plugins", "extensions", "packages", "boxes", "sync"];

/// Topgrade's id for a step's display name. The summary only has the name; most are the id in other words.
fn step_id(name: &str, known: &BTreeSet<&str>) -> Option<String> {
    let id = other_name(name)
        .or_else(|| same_letters(name, known))
        .or_else(|| same_letters(without_added_word(name)?, known))?;
    let runnable = known.contains(id) && !NEVER_RUN.contains(&id);
    runnable.then(|| id.to_owned())
}

fn other_name(name: &str) -> Option<&'static str> {
    // JetBrains' own name for IDEA is longer than Topgrade's id.
    if name.starts_with("JetBrains IntelliJ IDEA") {
        return Some("jetbrains_idea");
    }
    OTHER_NAMES.iter().find(|(other, _)| *other == name).map(|(_, id)| *id)
}

/// The known id with the same letters and digits, whatever stands between them.
fn same_letters<'a>(name: &str, known: &BTreeSet<&'a str>) -> Option<&'a str> {
    known.iter().copied().find(|id| letters(id) == letters(name))
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| letter.to_ascii_lowercase())
        .collect()
}

fn without_added_word(name: &str) -> Option<&str> {
    let (rest, last) = name.rsplit_once(' ')?;
    ADDED_WORDS
        .contains(&last.to_ascii_lowercase().as_str())
        .then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELP: &str = "--only <STEP>...\n [possible values: node, system, rustup, vscode, github_cli_extensions]";

    #[test]
    fn maps_only_installed_and_supported_steps() {
        let known = known_ids(HELP);
        let steps = from_summary(
            "Other output\n―― 12:00:00 - Summary ――\nnpm: OK\nWindows Update: OK\nRustup: FAILED\n\
             Visual Studio Code extensions: SKIPPED: dumb terminal\nOther: SKIPPED: missing",
            &known,
        );
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[0].id.as_deref(), Some("node"));
        assert_eq!(steps[0].status, READY);
        assert_eq!(steps[1].id, None, "Windows Update is never run");
        assert_eq!(steps[2].status, CHECK_FAILED);
        assert_eq!(steps[3].status, NEEDS_TERMINAL);
    }

    #[test]
    fn names_without_an_alias_become_snake_case_ids() {
        let known = known_ids(HELP);
        assert_eq!(
            step_id("GitHub CLI Extensions", &known).as_deref(),
            Some("github_cli_extensions")
        );
        assert_eq!(step_id("Something Unknown", &known), None);
    }

    #[test]
    fn a_step_listed_twice_is_shown_once_and_no_summary_means_no_steps() {
        let known = known_ids(HELP);
        assert_eq!(
            from_summary("―― 12:00:00 - Summary ――\nnpm: OK\nnpm: OK", &known).len(),
            1
        );
        assert!(from_summary("npm: OK", &known).is_empty());
    }

    /// Vim, Neovim and voom are three names in Topgrade's report, but one step: it must not run three times.
    #[test]
    fn a_step_with_several_names_is_shown_once() {
        let known = BTreeSet::from(["vim"]);
        let found = from_summary("―― 12:00:00 - Summary ――\nvim: OK\nNeovim: OK\nvoom: OK", &known);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id.as_deref(), Some("vim"));
    }

    #[test]
    fn every_step_that_may_run_is_in_one_share() {
        let known = BTreeSet::from(["a", "b", "c", "d", "e", "winget", "system"]);
        assert_eq!(shares(&known, 2), [vec!["a", "c", "e"], vec!["b", "d"]]);
        assert_eq!(shares(&BTreeSet::from(["a", "winget"]), 4), [["a"]], "no empty share");
    }

    #[test]
    fn what_others_need_comes_first_then_by_name() {
        let step = |name: &str, id: &str| TopgradeStep {
            name: name.into(),
            id: Some(id.into()),
            status: READY.into(),
        };
        let mut steps = [
            step("Tailscale", "tailscale"),
            step("cargo", "cargo"),
            step("bun", "bun"),
            step("rustup", "rustup"),
            step("Scoop", "scoop"),
        ];
        sort(&mut steps);
        assert_eq!(
            steps.map(|step| step.name),
            ["Scoop", "rustup", "cargo", "bun", "Tailscale"]
        );
    }

    #[test]
    fn help_without_a_step_list_knows_no_steps() {
        assert!(known_ids("Usage: topgrade [OPTIONS]").is_empty());
    }

    /// A German report, and a Chinese one, say the same as an English one.
    #[test]
    fn the_summary_is_read_in_other_languages() {
        let known = known_ids(HELP);
        let states = |report: &str| -> Vec<String> {
            assert!(has_summary(report));
            from_summary(report, &known)
                .into_iter()
                .map(|step| step.status)
                .collect()
        };
        let expected = [READY, CHECK_FAILED, NEEDS_TERMINAL];
        let german = "―― 12:00:00 - Zusammenfassung ――\nnpm: OK\nrustup: FEHLGESCHLAGEN\nPowerShell Modules Update: \
                      ÜBERSPRUNGEN: PowerShell kann in einem eingeschränkten Terminal nicht erkannt werden\n\
                      gup: ÜBERSPRUNGEN: nicht gefunden";
        assert_eq!(states(german), expected);
        let chinese = "―― 12:00:00 - 结果 ――\nnpm: 成功\nrustup: 失败\nPowerShell Modules Update: 跳过: \
                       无法在简易终端中检测 PowerShell\ngup: 跳过: x";
        assert_eq!(states(chinese), expected);
    }

    #[test]
    fn output_without_a_result_is_no_summary() {
        assert!(!has_summary("error: unexpected argument"));
        assert!(!has_summary("―― 12:00:00 - Scoop ――\nDry running: scoop update"));
    }

    /// Topgrade 18's names that aren't simply the id with spaces; each was shown as "Unavailable" once.
    #[test]
    fn names_with_more_or_other_words_find_their_step() {
        let pairs = [
            ("Android Studio Plugins", "android_studio"),
            ("Antigravity extensions", "antigravity"),
            ("Antigravity IDE extensions", "antigravity_ide"),
            ("apm", "atom"),
            ("ClamAV Databases", "clam_av_db"),
            ("Cursor extensions", "cursor"),
            ("falconf sync", "falconf"),
            ("HelixDB", "helix_db"),
            ("JetBrains Aqua Plugins", "jetbrains_aqua"),
            ("JetBrains CLion", "jetbrains_clion"),
            ("JetBrains IntelliJ IDEA Plugins", "jetbrains_idea"),
            ("JetBrains PyCharm Plugins", "jetbrains_pycharm"),
            ("LucidLink", "lucid_link"),
            ("Vagrant boxes", "vagrant"),
            ("Neovim", "vim"),
            ("Vite+", "vite_plus"),
            ("Visual Studio Code Insiders extensions", "vscode_insiders"),
            ("VSCodium extensions", "vscodium"),
            ("VSCodium Insiders extensions", "vscodium_insiders"),
            ("Windsurf extensions", "windsurf"),
            ("Yazi packages", "yazi"),
            ("Claude Code Plugins", "claude_code_plugins"),
        ];
        let known: BTreeSet<&str> = pairs.iter().map(|(_, id)| *id).chain(["claude_code"]).collect();
        for (name, id) in pairs {
            assert_eq!(step_id(name, &known).as_deref(), Some(id), "{name}");
        }
    }
}
