//! Linux and macOS: the printers are those of CUPS, asked through its own commands.

use super::{Errand, PAPERS, Paper, Printer, Sides, Skills, papers};
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// CUPS also looks for printers around the network: past this, one goes on with those it has found.
const PATIENCE: Duration = Duration::from_secs(12);

/// What a command of CUPS says, in English. Nothing if it is not there, or does not answer in time.
fn ask(program: &str, args: &[&str]) -> String {
    let mut command = Command::new(program);
    command.args(args).env("LC_ALL", "C").stdin(Stdio::null());
    // On a Mac it is the language of the system that counts, unless CUPS believes it is asked by a server.
    #[cfg(target_os = "macos")]
    command.env("SOFTWARE", "Velina").env("LANG", "C");
    let (out, answer) = mpsc::channel();
    // One that never answers is left to its thread.
    std::thread::spawn(move || out.send(command.output()));
    match answer.recv_timeout(PATIENCE) {
        Ok(Ok(said)) => String::from_utf8_lossy(&said.stdout).into_owned(),
        _ => String::new(),
    }
}

/// The printers there are, and which one the system would use. Slow: not for the thread of the window.
pub fn printers() -> (Vec<Printer>, usize) {
    listed(&ask("lpstat", &["-l", "-p", "-d"]), &ask("lpstat", &["-e"]))
}

/// `known` has the names people gave them; `around` also those that are found when they are needed.
fn listed(known: &str, around: &str) -> (Vec<Printer>, usize) {
    let mut all: Vec<Printer> = Vec::new();
    let mut usual = None;
    for line in known.lines() {
        if let Some(id) = line.strip_prefix("printer ").and_then(|l| l.split_whitespace().next()) {
            all.push(Printer {
                id: id.to_owned(),
                name: id.to_owned(),
            });
        } else if let (Some(name), Some(last)) = (line.trim_start().strip_prefix("Description:"), all.last_mut()) {
            if !name.trim().is_empty() {
                last.name = name.trim().to_owned();
            }
        } else if let Some(id) = line.strip_prefix("system default destination:") {
            usual = Some(id.trim().to_owned());
        }
    }
    for id in around.lines().map(str::trim).filter(|id| !id.is_empty()) {
        if all.iter().all(|printer| printer.id != id) {
            all.push(Printer {
                id: id.to_owned(),
                name: id.replace('_', " "),
            });
        }
    }
    let at = usual.and_then(|usual| all.iter().position(|printer| printer.id == usual));
    (all, at.unwrap_or(0))
}

/// Slow as well.
pub fn skills(printer: &str) -> Skills {
    able(&ask("lpoptions", &["-p", printer, "-l"]))
}

/// From lines such as "PageSize/Media Size: Letter *A4 A5", where the star is on what is in use.
fn able(options: &str) -> Skills {
    let find = |wanted: &str| {
        let line = options
            .lines()
            .find(|line| line.split(['/', ':']).next() == Some(wanted))?;
        Some(line.rsplit_once(':')?.1.split_whitespace().collect::<Vec<_>>())
    };
    let sizes = find("PageSize").unwrap_or_default();
    let has = |name: &str| sizes.iter().any(|size| size.trim_start_matches('*') == name);
    let told = PAPERS.iter().any(|(name, _)| has(name));
    // One that says nothing of what it can do is taken to do everything.
    let papers = papers(|name, _| !told || has(name));
    let in_use = |paper: &Paper| sizes.iter().any(|size| size.strip_prefix('*') == Some(&paper.name));
    Skills {
        usual: papers.iter().position(in_use).unwrap_or(0),
        papers,
        two_sided: options.trim().is_empty() || find("Duplex").is_some_and(|ways| ways.len() > 1),
    }
}

impl Errand {
    fn words(&self, sides: Sides) -> Vec<String> {
        let sides = match sides {
            Sides::One => "one-sided",
            Sides::LongEdge => "two-sided-long-edge",
            Sides::ShortEdge => "two-sided-short-edge",
        };
        let mut options = vec![
            format!("media={}", self.paper),
            format!("sides={sides}"),
            "collate=true".to_owned(),
            // The sheets are as big as the paper already.
            "print-scaling=none".to_owned(),
            "fit-to-page=false".to_owned(),
        ];
        if self.grey {
            options.push("print-color-mode=monochrome".to_owned());
        }
        let mut words = vec!["-d".to_owned(), self.printer.clone()];
        words.extend(["-n".to_owned(), self.copies.to_string()]);
        words.extend(["-t".to_owned(), self.title.clone()]);
        words.extend(options.into_iter().flat_map(|option| ["-o".to_owned(), option]));
        words
    }
}

/// Gives the PDF to CUPS, without leaving it in any file on the way.
pub(super) fn hand_over(pdf: &[u8], errand: &Errand, sides: Sides) -> Result<(), String> {
    let mut lp = Command::new("lp")
        .args(errand.words(sides))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("lp: {e}"))?;
    // Closed at the end of the line: there CUPS knows that it has it all.
    let given = lp.stdin.take().map(|mut to| to.write_all(pdf));
    let said = lp.wait_with_output().map_err(|e| e.to_string())?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        return Err(why.trim().trim_start_matches("lp: ").to_owned());
    }
    match given {
        Some(Err(e)) => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Arrange, Order, sides};
    use super::*;

    #[test]
    fn printers_are_read_from_what_cups_says() {
        let known = "printer Office is idle.  enabled since Thu\n\tForm mounted:\n\tDescription: Second floor\n\
                     printer Home now printing Home-3.\n\tDescription:\nsystem default destination: Home\n";
        let (all, usual) = listed(known, "Home\nOffice\nHP_Envy_6000\n");
        let names: Vec<_> = all.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        assert_eq!(
            names,
            [
                ("Office", "Second floor"),
                ("Home", "Home"),
                ("HP_Envy_6000", "HP Envy 6000")
            ]
        );
        assert_eq!(usual, 1);
        assert_eq!(listed("no system default destination\n", ""), (Vec::new(), 0));
    }

    #[test]
    fn a_printer_tells_what_it_can_do() {
        let told = able(
            "PageSize/Media Size: Letter Legal *A4 A5 A4.Borderless Custom.WIDTHxHEIGHT\n\
             Duplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble\n",
        );
        let names: Vec<_> = told.papers.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["A4", "A5", "Letter", "Legal"]);
        assert!(told.usual == 0 && told.two_sided);
        assert!(!able("PageSize/Media Size: *Letter A4\n").two_sided);
        // Not a word: everything is tried.
        let silent = able("");
        assert!(silent.papers.len() == PAPERS.len() && silent.two_sided);
    }

    #[test]
    fn the_printer_is_told_everything() {
        let errand = |arrange, two_sided| Errand {
            printer: "Home".into(),
            paper: "A4".into(),
            copies: 2,
            two_sided,
            grey: true,
            title: "a book.pdf".into(),
            order: Order {
                pages: vec![0, 1],
                paper: PAPERS[0].1,
                arrange,
                actual: false,
                notes: true,
                whole: false,
            },
        };
        let words = |arrange, two_sided| {
            let errand = errand(arrange, two_sided);
            let sheets = errand.order.sheets(&[(400.0, 600.0); 2]);
            errand.words(sides(arrange, two_sided, &sheets)).join(" ")
        };
        let one = words(Arrange::One, true);
        assert!(one.starts_with("-d Home -n 2 -t a book.pdf -o media=A4 -o sides=two-sided-long-edge"));
        assert!(one.ends_with("-o print-color-mode=monochrome"));
        assert!(words(Arrange::One, false).contains("sides=one-sided"));
        assert!(words(Arrange::Two, true).contains("sides=two-sided-short-edge"));
        assert!(words(Arrange::Booklet, false).contains("sides=two-sided-short-edge"));
    }
}
