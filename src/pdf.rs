//! Writes laid-out pages to a PDF with krilla. The fonts are embedded and
//! subset, so the file looks the same everywhere.

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::{Font, TextDirection};

use crate::layout::{self, Item, PAGE_H, PAGE_W, Rgb, Weight};
use crate::model::Invoice;

fn color(c: Rgb) -> rgb::Color {
    rgb::Color::new(c.0, c.1, c.2)
}

pub fn render(inv: &Invoice) -> Result<Vec<u8>, String> {
    let pages = layout::layout(inv);
    let regular = Font::new(layout::REGULAR.to_vec().into(), 0).ok_or("Font failed to load.")?;
    let semibold = Font::new(layout::SEMIBOLD.to_vec().into(), 0).ok_or("Font failed to load.")?;

    let mut doc = Document::new();
    let mut meta = Metadata::new()
        .title(format!("Invoice {}", inv.number))
        .creator(format!("Chit {}", env!("CARGO_PKG_VERSION")));
    if !inv.from.name.trim().is_empty() {
        meta = meta.authors(vec![inv.from.name.trim().to_string()]);
    }
    doc.set_metadata(meta);

    for p in &pages {
        let settings = PageSettings::from_wh(PAGE_W, PAGE_H).ok_or("Bad page size.")?;
        let mut page = doc.start_page_with(settings);
        let mut s = page.surface();
        for item in &p.items {
            match item {
                Item::Text {
                    x,
                    y,
                    size,
                    weight,
                    color: c,
                    text,
                } => {
                    s.set_fill(Some(Fill {
                        paint: color(*c).into(),
                        opacity: NormalizedF32::ONE,
                        rule: Default::default(),
                    }));
                    let font = match weight {
                        Weight::Regular => regular.clone(),
                        Weight::Semibold => semibold.clone(),
                    };
                    s.draw_text(
                        Point::from_xy(*x, *y),
                        font,
                        *size,
                        text,
                        false,
                        TextDirection::Auto,
                    );
                }
                Item::Rule {
                    x1,
                    x2,
                    y,
                    width,
                    color: c,
                } => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(*x1, *y);
                    pb.line_to(*x2, *y);
                    let Some(path) = pb.finish() else { continue };
                    s.set_fill(None);
                    s.set_stroke(Some(Stroke {
                        paint: color(*c).into(),
                        width: *width,
                        ..Default::default()
                    }));
                    s.draw_path(&path);
                    s.set_stroke(None);
                }
            }
        }
        s.finish();
        page.finish();
    }
    doc.finish()
        .map_err(|e| format!("Could not write the PDF: {e:?}"))
}

/// Renders and saves to `path`, writing to a temporary file first.
pub fn save(inv: &Invoice, path: &std::path::Path) -> Result<(), String> {
    let bytes = render(inv)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("pdf.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_pdf() {
        let inv = crate::layout::tests::sample(4);
        let bytes = render(&inv).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 2000);
    }
}

#[cfg(test)]
mod sample {
    /// Writes sample PDFs to look at: `CHIT_SAMPLE_DIR=/tmp cargo test sample -- --ignored`.
    #[test]
    #[ignore]
    fn write_samples() {
        let dir = std::path::PathBuf::from(std::env::var("CHIT_SAMPLE_DIR").unwrap());
        let mut inv = crate::layout::tests::sample(2);
        inv.from.business = "Sam's Cleaning".into();
        inv.from.phone = "021 000 0000".into();
        inv.from.tax_id = "123-456-789".into();
        inv.tax = crate::model::TaxMode::Added;
        inv.tax_rate = 15.0;
        inv.notes = "Thanks for the work this year.".into();
        super::save(&inv, &dir.join("sample-short.pdf")).unwrap();
        let long = crate::layout::tests::sample(40);
        super::save(&long, &dir.join("sample-long.pdf")).unwrap();
    }
}
