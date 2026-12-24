//! Topgrade prints in Windows' display language and has no option to change that, so its report is read in every
//! language it knows (its `locales/app.yml`, version 18). Pure text, used by `steps.rs` and `mod.rs`.

/// How Topgrade says a step went in its closing summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Failed,
    Skipped,
}

const OK: [&str; 4] = ["OK", "Gerai", "成功", "성공"];
const FAILED: [&str; 8] = [
    "FAILED",
    "NEPAVYKO",
    "FALLIDO",
    "ÉCHEC",
    "失败",
    "失敗",
    "FEHLGESCHLAGEN",
    "실패",
];
const SKIPPED: [&str; 8] = [
    "SKIPPED",
    "Praleista",
    "OMITIDO",
    "PASSÉ",
    "跳过",
    "略過",
    "ÜBERSPRUNGEN",
    "건너뜀",
];

/// "terminal" as it appears in the reason for skipping a step that needs one.
const TERMINAL: [&str; 4] = ["terminal", "终端", "終端", "터미널"];

/// What stands before and after the command in a dry run's "Dry running: scoop update".
const PLANNED: [(&str, &str); 8] = [
    ("Dry running:", ""),
    ("Bandomas paleidimas:", ""),
    ("Simulando:", ""),
    ("Simulation :", ""),
    ("正在模拟", "的运行过程"),
    ("正在模擬", "的執行過程"),
    ("Testlauf:", ""),
    ("모의 실행:", ""),
];

/// How a section's heading starts when Topgrade's output isn't a console: `―― 12:00:00 - Scoop ――`.
const HEADING: &str = "――";

pub fn verdict(word: &str) -> Option<Verdict> {
    if OK.contains(&word) {
        Some(Verdict::Ok)
    } else if FAILED.contains(&word) {
        Some(Verdict::Failed)
    } else if SKIPPED.contains(&word) {
        Some(Verdict::Skipped)
    } else {
        None
    }
}

pub fn mentions_terminal(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    TERMINAL.iter().any(|word| reason.contains(word))
}

/// The command in a dry run's line about it; `None` for any other line.
pub fn planned_command(line: &str) -> Option<&str> {
    let line = line.trim();
    PLANNED
        .iter()
        .find_map(|(before, after)| line.strip_prefix(before)?.strip_suffix(after))
        .map(str::trim)
}

/// The closing summary: what follows the last heading.
pub fn summary(report: &str) -> Option<&str> {
    let mut after_heading = None;
    let mut end = 0;
    for line in report.split_inclusive('\n') {
        end += line.len();
        if line.starts_with(HEADING) {
            after_heading = Some(&report[end..]);
        }
    }
    after_heading
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_command_is_read_in_every_language() {
        for line in [
            "Dry running: scoop update",
            "Bandomas paleidimas: scoop update",
            "Simulando: scoop update",
            "Simulation : scoop update",
            "正在模拟 scoop update 的运行过程",
            "正在模擬 scoop update 的執行過程",
            "Testlauf: scoop update",
            "모의 실행: scoop update",
        ] {
            assert_eq!(planned_command(line), Some("scoop update"), "{line}");
        }
        assert_eq!(planned_command("Updating Scoop..."), None);
    }

    #[test]
    fn the_summary_is_what_follows_the_last_heading() {
        let report = "―― 12:00:00 - npm ――\nDry running: npm\n―― 12:00:01 - Résumé ――\nnpm: OK\n";
        assert_eq!(summary(report), Some("npm: OK\n"));
        assert_eq!(summary("topgrade: error"), None);
    }
}
