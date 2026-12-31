//! Windows: the printers are those of the system, which draws the PDF for them itself.

use super::{Errand, PAPERS, Printer, Sides, Skills, papers};
use std::path::Path;
use winprint::printer::{FilePrinter as _, PrinterDevice, WinPdfPrinter};
use winprint::ticket::{
    Copies, FeatureOptionPackWithPredefined as _, PageMediaSize, PredefinedDuplexType, PredefinedPageOutputColor,
    PrintCapabilities, PrintTicket, PrintTicketBuilder,
};

/// The printers there are, and which one the system would use. Slow: not for the thread of the window.
pub fn printers() -> (Vec<Printer>, usize) {
    let all = PrinterDevice::all().unwrap_or_default();
    let usual = usual().and_then(|usual| all.iter().position(|printer| printer.name() == usual));
    let all = all.iter().map(|printer| Printer {
        id: printer.name().to_owned(),
        name: printer.name().to_owned(),
    });
    (all.collect(), usual.unwrap_or(0))
}

/// Written by Windows as "name,winspool,port".
fn usual() -> Option<String> {
    let told = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows NT\CurrentVersion\Windows")
        .and_then(|key| key.get_string("Device"))
        .ok()?;
    Some(told.split(',').next()?.to_owned())
}

fn device(printer: &str) -> Result<PrinterDevice, String> {
    let all = PrinterDevice::all().map_err(whole)?;
    let found = all.into_iter().find(|one| one.name() == printer);
    found.ok_or_else(|| format!("{printer} is not there any more"))
}

/// An error with what caused it: by itself it only says at what point it was.
fn whole(error: impl std::error::Error) -> String {
    let mut said = error.to_string();
    let mut cause = error.source();
    while let Some(deeper) = cause {
        said = format!("{said}: {deeper}");
        cause = deeper.source();
    }
    said
}

/// Whether it is this paper, given in points: the printers round to a millimetre or so.
fn fits(media: &PageMediaSize, (w, h): (f64, f64)) -> bool {
    let near = |micron: u32, points: f64| (f64::from(micron) / 25_400.0 * 72.0 - points).abs() < 4.0;
    let size = media.size();
    near(size.width_in_micron(), w) && near(size.height_in_micron(), h)
}

/// Slow as well.
pub fn skills(printer: &str) -> Skills {
    // One that says nothing of what it can do is taken to do everything.
    let told = device(printer).and_then(|device| {
        let can = PrintCapabilities::fetch(&device).map_err(whole)?;
        Ok((device, can))
    });
    let Ok((device, can)) = told else {
        return Skills::any();
    };
    let has = |size| can.page_media_sizes().any(|media| fits(&media, size));
    let papers = papers(|_, size| has(size));
    if papers.is_empty() {
        return Skills::any();
    }
    // What it is set to names the paper by the same words as what it can do.
    let set = PrintTicket::default_for(&device).unwrap_or_default().into_xml();
    let set = String::from_utf8_lossy(&set).into_owned();
    let in_use = |name: &str| match name {
        "A3" | "A4" | "A5" | "A6" => set.contains(&format!("ISO{name}\"")),
        _ => set.contains(&format!("NorthAmerica{name}\"")),
    };
    Skills {
        usual: papers.iter().position(|paper| in_use(&paper.name)).unwrap_or(0),
        papers,
        two_sided: can
            .duplexes()
            .any(|way| way.as_predefined_name() == Some(PredefinedDuplexType::TwoSidedLongEdge)),
    }
}

/// Everything the printer is told, among what it says it can do.
fn ticket(device: &PrinterDevice, errand: &Errand, sides: Sides) -> Result<PrintTicket, String> {
    let can = PrintCapabilities::fetch(device).map_err(whole)?;
    let mut ticket = PrintTicketBuilder::new(device).map_err(whole)?;
    let size = PAPERS
        .iter()
        .find(|(name, _)| *name == errand.paper)
        .map(|(_, size)| *size);
    let paper = size.and_then(|size| can.page_media_sizes().find(|media| fits(media, size)));
    if let Some(paper) = paper {
        ticket.merge(paper).map_err(whole)?;
    }
    let way = match sides {
        Sides::One => PredefinedDuplexType::OneSided,
        Sides::LongEdge => PredefinedDuplexType::TwoSidedLongEdge,
        Sides::ShortEdge => PredefinedDuplexType::TwoSidedShortEdge,
    };
    if let Some(way) = can.duplexes().find(|one| one.as_predefined_name() == Some(way)) {
        ticket.merge(way).map_err(whole)?;
    }
    if errand.grey {
        let grey = |wanted| {
            can.page_output_colors()
                .find(|one| one.as_predefined_name() == Some(wanted))
        };
        let grey = grey(PredefinedPageOutputColor::Grayscale).or_else(|| grey(PredefinedPageOutputColor::Monochrome));
        if let Some(grey) = grey {
            ticket.merge(grey).map_err(whole)?;
        }
    }
    if errand.copies > 1 {
        let copies = Copies(u16::try_from(errand.copies).unwrap_or(u16::MAX));
        ticket.merge(copies).map_err(whole)?;
    }
    ticket.build().map_err(whole)
}

/// Gives the PDF to the printer, and waits for it to be in its queue. Windows wants it in a file, which has the name the
/// queue shows and is gone right after.
pub(super) fn hand_over(pdf: &[u8], errand: &Errand, sides: Sides) -> Result<(), String> {
    let device = device(&errand.printer)?;
    let ticket = ticket(&device, errand, sides)?;
    let folder = tempfile::tempdir().map_err(whole)?;
    let name = Path::new(&errand.title).file_name().unwrap_or("Velina".as_ref());
    let file = folder.path().join(name);
    std::fs::write(&file, pdf).map_err(whole)?;
    WinPdfPrinter::new(device).print(&file, ticket).map_err(whole)
}
