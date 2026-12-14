//! Uses the system's own UI font for the window, with a semibold weight for
//! headings, and adds the invoice font (IBM Plex Sans) for the page preview.
//! Falls back to egui's font when no system font is found.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontTweak};
use eframe::epaint::text::VariationCoords;
use std::sync::Arc;

/// The family name for headings.
pub const SEMIBOLD: &str = "semibold";
/// The invoice font, for the preview.
pub const PAPER: &str = "paper";
pub const PAPER_SEMIBOLD: &str = "paper-semibold";

/// Candidates for (regular, semibold). The same file twice means a variable
/// font whose weight is set with the `wght` axis.
fn candidates() -> &'static [(&'static str, &'static str)] {
    #[cfg(target_os = "macos")]
    return &[(
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/SFNS.ttf",
    )];
    #[cfg(windows)]
    return &[
        (
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\seguisb.ttf",
        ),
        (
            "C:\\Windows\\Fonts\\SegUIVar.ttf",
            "C:\\Windows\\Fonts\\SegUIVar.ttf",
        ),
    ];
    #[cfg(all(unix, not(target_os = "macos")))]
    return &[
        (
            "/usr/share/fonts/opentype/inter/InterVariable.ttf",
            "/usr/share/fonts/opentype/inter/InterVariable.ttf",
        ),
        (
            "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
            "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
        ),
        (
            "/usr/share/fonts/cantarell/Cantarell-VF.otf",
            "/usr/share/fonts/cantarell/Cantarell-VF.otf",
        ),
        (
            "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
            "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
        ),
        (
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        ),
        (
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
        ),
        (
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
        ),
        (
            "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
        ),
        (
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ),
    ];
}

fn face(bytes: Vec<u8>, weight: Option<f32>) -> FontData {
    let mut data = FontData::from_owned(bytes);
    if let Some(w) = weight {
        data.tweak = FontTweak {
            // SF's default optical size is for display text; text sizes
            // want the smallest, which is wider spaced and easier to read.
            // Fonts without these axes ignore them.
            coords: VariationCoords::new([(b"wght", w), (b"opsz", 17.0)]),
            ..Default::default()
        };
    }
    data
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let mut semibold_name = None;
    for (regular, semibold) in candidates() {
        let Ok(r) = std::fs::read(regular) else {
            continue;
        };
        let variable = regular == semibold;
        let s = if variable {
            Some(r.clone())
        } else {
            std::fs::read(semibold).ok()
        };
        defs.font_data
            .insert("ui".into(), Arc::new(face(r, variable.then_some(400.0))));
        if let Some(s) = s {
            defs.font_data.insert(
                "ui-semibold".into(),
                Arc::new(face(s, variable.then_some(600.0))),
            );
            semibold_name = Some("ui-semibold");
        }
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".into());
        log::info!("ui font: {regular}");
        break;
    }
    // The semibold family falls back to the regular fonts for any missing glyph.
    let mut family: Vec<String> = semibold_name.into_iter().map(String::from).collect();
    family.extend(defs.families[&FontFamily::Proportional].iter().cloned());
    defs.families
        .insert(FontFamily::Name(SEMIBOLD.into()), family);
    for (name, bytes) in [
        (PAPER, crate::layout::REGULAR),
        (PAPER_SEMIBOLD, crate::layout::SEMIBOLD),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut fam = vec![name.to_string()];
        fam.extend(defs.families[&FontFamily::Proportional].iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), fam);
    }
    ctx.set_fonts(defs);
}
