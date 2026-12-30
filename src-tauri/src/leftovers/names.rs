//! Comparing the names of apps and publishers with the names of folders and registry keys. A match has to be the whole
//! name: a wrong one would show someone else's files as left behind, a missed one only costs disk space.
//! Used by `find.rs`, `guard.rs` and `uninstall/entries.rs`.

/// What an app's name may end with that its folder doesn't have, in brackets.
const BUILDS: [&str; 7] = ["x64", "x86", "arm64", "64-bit", "64bit", "32-bit", "32bit"];
/// What a company's name may end with that its folder doesn't have.
const COMPANY_ENDINGS: [&str; 19] = [
    "inc",
    "incorporated",
    "llc",
    "ltd",
    "limited",
    "gmbh",
    "ag",
    "corp",
    "corporation",
    "co",
    "company",
    "sa",
    "srl",
    "s.r.o",
    "bv",
    "ab",
    "oy",
    "plc",
    "pty",
];
/// Windows doesn't allow these in a folder's name; a name with one could also lead somewhere else.
const NOT_IN_NAMES: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// "Example Player 5.2 (64-bit)" → "Example Player".
pub fn app(name: &str) -> &str {
    let mut name = name.trim();
    loop {
        let shorter = without_version(without_build(name));
        if shorter.len() == name.len() {
            return name;
        }
        name = shorter;
    }
}

/// "Example Software Co., Ltd." → "Example Software".
pub fn publisher(name: &str) -> &str {
    let mut name = name.trim();
    while let Some((before, last)) = name.rsplit_once([' ', ',']) {
        let last = last.trim_end_matches('.').to_lowercase();
        let before = before.trim_end_matches([' ', ',']);
        if before.is_empty() || !COMPANY_ENDINGS.contains(&last.as_str()) {
            break;
        }
        name = before;
    }
    name
}

pub fn is_same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The folder or key names that stand for this app alone, without a publisher around them.
pub fn of_app(name: &str) -> Vec<String> {
    usable([name.trim(), app(name)])
}

pub fn of_publisher(name: &str) -> Vec<String> {
    usable([name.trim(), publisher(name)])
}

/// The names inside the publisher's folder. "Example Player" by "Example" may lie in `Example\Player`: together that is
/// still the whole name.
pub fn of_app_inside(app_name: &str, publisher_name: &str) -> Vec<String> {
    let mut names = of_app(app_name);
    let start = format!("{} ", publisher(publisher_name).to_lowercase());
    if let Some(rest) = app(app_name).to_lowercase().strip_prefix(&start) {
        names.extend(usable([rest]));
    }
    names
}

fn usable<const N: usize>(names: [&str; N]) -> Vec<String> {
    let mut usable: Vec<String> = Vec::new();
    for name in names {
        let is_new = !usable.iter().any(|known| is_same(known, name));
        if is_new && is_usable(name) {
            usable.push(name.to_owned());
        }
    }
    usable
}

/// Windows drops a dot or space at the end of a folder's name, so one with it would name another folder.
fn is_usable(name: &str) -> bool {
    !name.is_empty() && !name.ends_with(['.', ' ']) && !name.contains(NOT_IN_NAMES) && !name.contains(char::is_control)
}

fn without_build(name: &str) -> &str {
    let Some((before, inside)) = name.strip_suffix(')').and_then(|name| name.rsplit_once('(')) else {
        return name;
    };
    let inside = inside.to_lowercase();
    let build = inside.strip_suffix(" edition").unwrap_or(&inside);
    let before = before.trim_end();
    if before.is_empty() || !BUILDS.contains(&build) {
        return name;
    }
    before
}

/// Only with a dot in it: "Orchard 2" may be another app than "Orchard".
fn without_version(name: &str) -> &str {
    let Some((before, last)) = name.rsplit_once(' ') else {
        return name;
    };
    let numbers = last.strip_prefix(['v', 'V']).unwrap_or(last);
    let is_number = |part: &str| !part.is_empty() && part.chars().all(|digit| digit.is_ascii_digit());
    if numbers.contains('.') && numbers.split('.').all(is_number) {
        before.trim_end()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_name_loses_its_version_and_build() {
        let same = [
            "Example Player",
            "Example Player 5.2",
            "Example Player v5.2.1 (64-bit)",
            "Example Player (x64) 5.2",
            "Example Player (64-bit edition)",
        ];
        for name in same {
            assert_eq!(app(name), "Example Player", "{name}");
        }
        assert_eq!(app("Example 2"), "Example 2", "may be another app");
        assert_eq!(app("Example (Beta)"), "Example (Beta)");
        assert_eq!(app("(x64)"), "(x64)", "never nothing");
        assert_eq!(app("5.2"), "5.2");
    }

    #[test]
    fn a_publisher_loses_its_company_endings() {
        assert_eq!(publisher("Example Software Co., Ltd."), "Example Software");
        assert_eq!(publisher("Example, Inc."), "Example");
        assert_eq!(publisher("Example s.r.o."), "Example");
        assert_eq!(publisher("The Example Company"), "The Example");
        assert_eq!(publisher("Incorporated"), "Incorporated", "never nothing");
        assert_eq!(publisher("Example Labs"), "Example Labs");
    }

    #[test]
    fn a_name_may_be_spread_over_the_publishers_folder() {
        assert_eq!(
            of_app_inside("Example Player 5.2", "Example Inc."),
            ["Example Player 5.2", "Example Player", "player"]
        );
        assert_eq!(
            of_app_inside("Examples", "Example"),
            ["Examples"],
            "not a part of a word"
        );
    }

    #[test]
    fn a_name_that_could_lead_elsewhere_is_not_used() {
        for name in [r"..\..\Windows", "..", ".", "a/b", "C:", "Example.", " ", "", "a\nb"] {
            assert!(of_app(name).is_empty(), "{name}");
            assert!(of_publisher(name).is_empty(), "{name}");
        }
        assert_eq!(of_app(" Example "), ["Example"]);
    }
}
