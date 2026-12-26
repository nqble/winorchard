//! Made-up leftovers for sample mode, one app for each look of the page. None of the places exists.

use super::{Kind, Leftover, Problem, Reason, Stayed};
use crate::sample;
use crate::winget::Package;

/// `None` for what isn't a sample app.
pub fn of(app: &Package) -> Option<Stayed> {
    let name = app.id.rsplit('.').next().filter(|_| sample::is_sample_id(&app.id))?;
    let items = match name {
        "Printer" => every_kind(),
        "Viewer" => vec![folder(
            r"D:\Apps\Orchard Image Viewer",
            Reason::InstalledHere,
            Some(3_480_000_000.0),
        )],
        _ => Vec::new(),
    };
    Some(Stayed {
        listed_as: app.name.clone(),
        items,
    })
}

/// The settings folder is in use, to see how that looks; the rest goes.
pub fn problem(item: &Leftover) -> Option<Problem> {
    let is_settings = item.kind == Kind::Folder && item.reason == Reason::NamedAfterApp;
    is_settings.then_some(Problem::InUse)
}

fn every_kind() -> Vec<Leftover> {
    const PROGRAM: &str = r"C:\Users\Sample\AppData\Local\Programs\Orchard Printer\printer.exe";
    let opened = |kind, place: &str| Leftover {
        program: Some(PROGRAM.into()),
        ..Leftover::new(kind, place.into(), Reason::OpensNothing)
    };
    vec![
        folder(
            r"C:\Users\Sample\AppData\Local\Programs\Orchard Printer",
            Reason::Empty,
            None,
        ),
        opened(
            Kind::Shortcut,
            r"C:\Users\Sample\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Orchard Printer.lnk",
        ),
        opened(
            Kind::Startup,
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run\Orchard Printer",
        ),
        opened(Kind::Task, r"\Orchard Printer ink check"),
        folder(
            r"C:\Users\Sample\AppData\Roaming\Orchard\Printer",
            Reason::NamedAfterApp,
            Some(12_400_000.0),
        ),
        Leftover::new(
            Kind::RegistryKey,
            r"HKEY_CURRENT_USER\Software\Orchard\Printer".into(),
            Reason::NamedAfterApp,
        ),
    ]
}

fn folder(place: &str, reason: Reason, bytes: Option<f64>) -> Leftover {
    Leftover {
        bytes,
        ..Leftover::new(Kind::Folder, place.into(), reason)
    }
}
