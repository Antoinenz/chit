//! Paints laid-out pages in the window, from the same item list the PDF uses.

use eframe::egui::{self, Color32, FontFamily, FontId, Pos2, Sense, Stroke, Vec2};

use crate::fonts::{PAPER, PAPER_SEMIBOLD};
use crate::layout::{self, Item, PAGE_H, PAGE_W, Page, Rgb, Weight};

fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

fn family(w: Weight) -> FontFamily {
    FontFamily::Name(match w {
        Weight::Regular => PAPER.into(),
        Weight::Semibold => PAPER_SEMIBOLD.into(),
    })
}

/// egui's font size and the PDF's point size measure different things, so
/// find the factor that makes egui's text as wide as the PDF's.
fn calibration(ui: &egui::Ui) -> f32 {
    let id = egui::Id::unique("chit-paper-calibration");
    if let Some(k) = ui.data(|d| d.get_temp::<f32>(id)) {
        return k;
    }
    let sample = "Invoice 0123 Hamburgefonstiv";
    let ours = layout::width(sample, 100.0, Weight::Regular);
    let galley = ui.painter().layout_no_wrap(
        sample.into(),
        FontId::new(100.0, family(Weight::Regular)),
        Color32::BLACK,
    );
    let theirs = galley.size().x;
    let k = if theirs > 1.0 { ours / theirs } else { 1.0 };
    ui.data_mut(|d| d.insert_temp(id, k));
    k
}

/// Draws one page `width` points wide and returns its response.
pub fn page(ui: &mut egui::Ui, p: &Page, width: f32) -> egui::Response {
    let k = calibration(ui);
    let scale = width / PAGE_W;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, PAGE_H * scale), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let painter = ui.painter_at(rect.expand(8.0));
    // A soft edge so the page reads as paper in light and dark mode.
    for (i, a) in [(3.0, 10u8), (1.5, 18), (0.5, 30)] {
        painter.rect_filled(rect.expand(i), 3.0, Color32::from_black_alpha(a));
    }
    painter.rect_filled(rect, 2.0, Color32::WHITE);
    let at = |x: f32, y: f32| Pos2::new(rect.min.x + x * scale, rect.min.y + y * scale);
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
                let galley = painter.layout_no_wrap(
                    text.clone(),
                    FontId::new(size * scale * k, family(*weight)),
                    color(*c),
                );
                let baseline = galley
                    .rows
                    .first()
                    .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
                    .unwrap_or(galley.size().y * 0.8);
                let pos = at(*x, *y) - Vec2::new(0.0, baseline);
                painter.galley(pos, galley, color(*c));
            }
            Item::Rule {
                x1,
                x2,
                y,
                width,
                color: c,
            } => {
                painter.line_segment(
                    [at(*x1, *y), at(*x2, *y)],
                    Stroke::new((width * scale).max(0.5), color(*c)),
                );
            }
        }
    }
    resp
}

/// All pages, one under the other, centred in the available width.
pub fn pages(ui: &mut egui::Ui, pages: &[Page]) {
    let width = (ui.available_width() - 24.0).clamp(160.0, 900.0);
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        for p in pages {
            page(ui, p, width);
            ui.add_space(16.0);
        }
    });
}
