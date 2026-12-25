//! What a tool prints while it runs, as lines the window can show: without color codes, and with a progress bar that
//! redraws itself kept to its one line. The window gets only what changed since the last time (`LogPart`).
//! Pure text; `process.rs` reads it from the tool, `logs.rs` sends it on, `ui/tools/logParts.ts` puts it together.

use std::collections::VecDeque;

use serde::Serialize;
use specta::Type;

/// Enough to see what went wrong. The oldest lines go first.
const MAX_LINES: usize = 2000;
/// A line this long is data, not a message.
const MAX_LINE_BYTES: usize = 4000;

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
const BACKSPACE: u8 = 0x08;

/// Which of its two outputs a tool printed to. Each has its own unfinished line.
#[derive(Clone, Copy)]
pub enum Stream {
    Output = 0,
    Errors = 1,
}

/// Lines that replace everything from line number `from` on. Lines are counted from the start of the run.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct LogPart {
    /// One higher than the part before it, so the window notices when it missed one.
    pub revision: u32,
    /// The oldest line that is still kept.
    pub first: u32,
    pub from: u32,
    pub lines: Vec<String>,
}

#[derive(Default)]
pub struct Log {
    first: u32,
    lines: VecDeque<String>,
    revision: u32,
    /// The first line that changed since the last part.
    changed_from: Option<u32>,
    streams: [Unfinished; 2],
}

impl Log {
    /// Empties the log for the tool's next run. Its first part tells a window that shows the old one.
    pub fn start_over(&mut self) {
        *self = Log {
            revision: self.revision,
            changed_from: Some(0),
            ..Log::default()
        };
    }

    pub fn write(&mut self, stream: Stream, bytes: &[u8]) {
        let mut unfinished = std::mem::take(&mut self.streams[stream as usize]);
        for byte in bytes {
            if unfinished.read(*byte) {
                self.show(&mut unfinished);
                unfinished.end_line();
            }
        }
        if !unfinished.text.is_empty() {
            self.show(&mut unfinished);
        }
        self.streams[stream as usize] = unfinished;
    }

    /// What changed since the last call.
    pub fn next_part(&mut self) -> Option<LogPart> {
        let from = self.changed_from.take()?.max(self.first);
        self.revision += 1;
        Some(self.part(from))
    }

    pub fn whole(&self) -> LogPart {
        self.part(self.first)
    }

    fn part(&self, from: u32) -> LogPart {
        let skipped = (from - self.first) as usize;
        LogPart {
            revision: self.revision,
            first: self.first,
            from,
            lines: self.lines.iter().skip(skipped).cloned().collect(),
        }
    }

    /// Puts the line on its place in the log: a new one, or the one it started on.
    fn show(&mut self, line: &mut Unfinished) {
        let text = String::from_utf8_lossy(&line.text).trim_end().to_owned();
        let next = self.first + self.lines.len() as u32;
        let number = line.number.filter(|number| *number >= self.first).unwrap_or(next);
        if number == next {
            self.lines.push_back(text);
        } else {
            self.lines[(number - self.first) as usize] = text;
        }
        line.number = Some(number);
        self.changed_from = Some(self.changed_from.map_or(number, |from| from.min(number)));
        if self.lines.len() > MAX_LINES {
            self.lines.pop_front();
            self.first += 1;
        }
    }
}

/// The line a stream is still writing.
#[derive(Default)]
struct Unfinished {
    text: Vec<u8>,
    /// Its line in the log, once it is there.
    number: Option<u32>,
    /// The tool went back to the start of the line: what comes next replaces it.
    rewound: bool,
    code: Code,
}

/// Where in a terminal code (such as "\x1b[31m" for red) the text is.
#[derive(Default)]
enum Code {
    #[default]
    None,
    Started,
    /// "\x1b[", with what followed so far.
    Control(Vec<u8>),
    /// "\x1b]", such as a window title.
    Title,
}

impl Unfinished {
    /// Takes one byte; true at the end of the line.
    fn read(&mut self, byte: u8) -> bool {
        if self.is_code(byte) {
            return false;
        }
        match byte {
            b'\n' => return true,
            b'\r' => self.rewound = true,
            BACKSPACE => drop_last_character(&mut self.text),
            b'\t' | b' '.. => self.add(byte),
            _ => {}
        }
        false
    }

    fn add(&mut self, byte: u8) {
        if std::mem::take(&mut self.rewound) {
            self.text.clear();
        }
        if self.text.len() < MAX_LINE_BYTES {
            self.text.push(byte);
        }
    }

    fn end_line(&mut self) {
        self.text.clear();
        self.number = None;
        self.rewound = false;
    }

    /// Whether the byte belongs to a terminal code, which isn't shown.
    fn is_code(&mut self, byte: u8) -> bool {
        self.code = match (std::mem::take(&mut self.code), byte) {
            (_, ESCAPE) => Code::Started,
            (Code::None, _) => return false,
            (Code::Started, b'[') => Code::Control(Vec::new()),
            (Code::Started, b']') => Code::Title,
            (Code::Started, _) | (Code::Title, BELL) => Code::None,
            (Code::Title, _) => Code::Title,
            (Code::Control(parameters), b'@'..=b'~') => {
                self.obey(&parameters, byte);
                Code::None
            }
            (Code::Control(mut parameters), _) => {
                parameters.push(byte);
                Code::Control(parameters)
            }
        };
        true
    }

    /// Of all codes only those that redraw the line matter: "erase the line" and "go to its first column".
    fn obey(&mut self, parameters: &[u8], command: u8) {
        match (command, parameters) {
            (b'K', b"2") => self.text.clear(),
            (b'G', b"" | b"1") => self.rewound = true,
            _ => {}
        }
    }
}

/// A character can be several bytes; all but the first start with the bits 10.
fn drop_last_character(text: &mut Vec<u8>) {
    while text.pop().is_some_and(|byte| byte & 0b1100_0000 == 0b1000_0000) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(text: &str) -> Vec<String> {
        let mut log = Log::default();
        // One byte at a time: a tool's output can be cut anywhere.
        for byte in text.as_bytes() {
            log.write(Stream::Output, &[*byte]);
        }
        log.whole().lines
    }

    #[test]
    fn lines_lose_their_colors_and_titles() {
        assert_eq!(
            lines_of("\x1b[1;32mUpdating\x1b[0m Scoop…\r\n\x1b]0;title\x07Done\n"),
            ["Updating Scoop…", "Done"]
        );
    }

    #[test]
    fn a_progress_bar_stays_on_its_line() {
        assert_eq!(
            lines_of("Start\n 10%\r 50%\r100%\nEnd\n"),
            ["Start", "100%", "End"].map(String::from)
        );
        assert_eq!(lines_of("|\x08/\x08-"), ["-"]);
        assert_eq!(lines_of("10%\x1b[2K\x1b[1G20%"), ["20%"]);
    }

    #[test]
    fn a_part_holds_only_what_changed() {
        let mut log = Log::default();
        log.write(Stream::Output, b"one\ntw");
        assert_eq!(log.next_part().unwrap().lines, ["one", "tw"]);
        assert_eq!(log.next_part(), None);
        log.write(Stream::Output, b"o\nthree\n");
        let part = log.next_part().unwrap();
        assert_eq!((part.revision, part.from), (2, 1));
        assert_eq!(part.lines, ["two", "three"]);
    }

    #[test]
    fn a_log_that_starts_over_carries_on_counting_its_parts() {
        let mut log = Log::default();
        log.write(Stream::Output, b"old\nhalf");
        assert_eq!(log.next_part().unwrap().revision, 1);
        log.start_over();
        let part = log.next_part().unwrap();
        assert_eq!((part.revision, part.first, part.from), (2, 0, 0));
        assert!(part.lines.is_empty());
        log.write(Stream::Output, b"new\n");
        assert_eq!(log.whole().lines, ["new"]);
    }

    #[test]
    fn errors_dont_break_into_an_unfinished_line() {
        let mut log = Log::default();
        log.write(Stream::Output, b"Updating");
        log.write(Stream::Errors, b"warning: old\n");
        log.write(Stream::Output, b" Scoop\n");
        assert_eq!(log.whole().lines, ["Updating Scoop", "warning: old"]);
    }

    #[test]
    fn a_long_log_keeps_its_newest_lines() {
        let mut log = Log::default();
        for number in 0..MAX_LINES + 5 {
            log.write(Stream::Output, format!("{number}\n").as_bytes());
        }
        let part = log.next_part().unwrap();
        assert_eq!((part.first, part.from), (5, 5));
        assert_eq!(part.lines.len(), MAX_LINES);
        assert_eq!(part.lines[0], "5");
    }
}
