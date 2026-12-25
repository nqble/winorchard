//! Made-up leftovers for sample mode, one app for each look of the page. None of the places exists.

use super::{Kind, Leftover, Reason, Stayed};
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

fn every_kind() -> Vec<Leftover> {
    const PROGRAM: &str = r"C:\Users\Sample\AppData\Local\Programs\Orchard Printer\printer.exe";
    let opened = |kind, place: &str| Leftover {
        number: 0,
        kind,
        place: place.into(),
        reason: Reason::OpensNothing,
        program: Some(PROGRAM.into()),
        bytes: None,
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
        Leftover {
            number: 0,
            kind: Kind::RegistryKey,
            place: r"HKEY_CURRENT_USER\Software\Orchard\Printer".into(),
            reason: Reason::NamedAfterApp,
            program: None,
            bytes: None,
        },
    ]
}

fn folder(place: &str, reason: Reason, bytes: Option<f64>) -> Leftover {
    Leftover {
        number: 0,
        kind: Kind::Folder,
        place: place.into(),
        reason,
        program: None,
        bytes,
    }
}
