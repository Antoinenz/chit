//! Lays an invoice out on A4 pages as a list of text runs and rules, in
//! points from the top-left corner. The PDF writer and the on-screen preview
//! both draw from this list, so the preview is the PDF.

use std::sync::OnceLock;

use crate::model::{DateStyle, Invoice, LineDate, Status, TaxMode, format_percent, format_qty};

pub const PAGE_W: f32 = 595.28;
pub const PAGE_H: f32 = 841.89;
const M: f32 = 56.0;

pub static REGULAR: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
pub static SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const INK: Rgb = Rgb(28, 28, 26);
pub const MUTED: Rgb = Rgb(112, 112, 106);
pub const RULE: Rgb = Rgb(214, 214, 208);
pub const GREEN: Rgb = Rgb(38, 120, 70);

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// `y` is the baseline.
    Text {
        x: f32,
        y: f32,
        size: f32,
        weight: Weight,
        color: Rgb,
        text: String,
    },
    Rule {
        x1: f32,
        x2: f32,
        y: f32,
        width: f32,
        color: Rgb,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
}

// ------------------------------------------------------------------ metrics

fn face(w: Weight) -> &'static rustybuzz::Face<'static> {
    static R: OnceLock<rustybuzz::Face<'static>> = OnceLock::new();
    static S: OnceLock<rustybuzz::Face<'static>> = OnceLock::new();
    match w {
        Weight::Regular => R.get_or_init(|| rustybuzz::Face::from_slice(REGULAR, 0).unwrap()),
        Weight::Semibold => S.get_or_init(|| rustybuzz::Face::from_slice(SEMIBOLD, 0).unwrap()),
    }
}

/// Width of `text` in points, shaped the same way the PDF writer shapes it.
pub fn width(text: &str, size: f32, w: Weight) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let f = face(w);
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    buf.guess_segment_properties();
    let out = rustybuzz::shape(f, &[], buf);
    let units: i32 = out.glyph_positions().iter().map(|p| p.x_advance).sum();
    units as f32 * size / f.units_per_em() as f32
}

/// Breaks `text` into lines no wider than `max`, keeping its own line breaks.
pub fn wrap(text: &str, size: f32, w: Weight, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if width(&candidate, size, w) <= max || line.is_empty() {
                line = candidate;
                // A single word wider than the line: cut it by characters.
                while width(&line, size, w) > max && line.chars().count() > 1 {
                    let mut cut = String::new();
                    for ch in line.chars() {
                        let next = format!("{cut}{ch}");
                        if width(&next, size, w) > max && !cut.is_empty() {
                            break;
                        }
                        cut = next;
                    }
                    let rest = line[cut.len()..].to_string();
                    out.push(cut);
                    line = rest;
                }
            } else {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            }
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

// ------------------------------------------------------------------- writer

struct Writer {
    pages: Vec<Page>,
    y: f32,
}

impl Writer {
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }

    fn text(&mut self, x: f32, y: f32, size: f32, weight: Weight, color: Rgb, text: &str) {
        if text.is_empty() {
            return;
        }
        self.page().items.push(Item::Text {
            x,
            y,
            size,
            weight,
            color,
            text: text.to_string(),
        });
    }

    fn right(&mut self, x: f32, y: f32, size: f32, weight: Weight, color: Rgb, text: &str) {
        let w = width(text, size, weight);
        self.text(x - w, y, size, weight, color, text);
    }

    fn rule(&mut self, x1: f32, x2: f32, y: f32, width: f32, color: Rgb) {
        self.page().items.push(Item::Rule {
            x1,
            x2,
            y,
            width,
            color,
        });
    }

    /// Starts a new page if `need` points don't fit below the cursor.
    fn room(&mut self, need: f32) -> bool {
        if self.y + need > PAGE_H - M {
            self.pages.push(Page::default());
            self.y = M + 10.0;
            true
        } else {
            false
        }
    }
}

fn nonempty_lines(s: &str) -> impl Iterator<Item = &str> {
    s.lines().map(str::trim).filter(|l| !l.is_empty())
}

// ------------------------------------------------------------------- layout

struct Cols {
    date: Option<(f32, f32)>,
    desc: (f32, f32),
    qty: Option<f32>,
    price: Option<f32>,
    amount: f32,
}

pub fn layout(inv: &Invoice) -> Vec<Page> {
    let from = &inv.from;
    let style: DateStyle = from.date_style;
    let money = |c| from.money(c);
    let mut w = Writer {
        pages: vec![Page::default()],
        y: 0.0,
    };
    let right_edge = PAGE_W - M;

    // ---- sender, top left
    let mut y = M + 14.0;
    let title = from.label().to_string();
    w.text(M, y, 13.0, Weight::Semibold, INK, &title);
    y += 18.0;
    let mut left = Vec::new();
    if !from.business.trim().is_empty() && !from.name.trim().is_empty() {
        left.push(from.name.trim().to_string());
    }
    left.extend(nonempty_lines(&from.address).map(String::from));
    if !from.phone.trim().is_empty() {
        left.push(from.phone.trim().to_string());
    }
    if !from.email.trim().is_empty() {
        left.push(from.email.trim().to_string());
    }
    if !from.tax_id.trim().is_empty() {
        left.push(format!(
            "{} number {}",
            from.tax_label.trim(),
            from.tax_id.trim()
        ));
    }
    for l in &left {
        w.text(M, y, 9.5, Weight::Regular, MUTED, l);
        y += 13.5;
    }
    let left_bottom = y;

    // ---- title and details, top right
    let mut ry = M + 20.0;
    w.right(right_edge, ry, 28.0, Weight::Semibold, INK, "Invoice");
    ry += 26.0;
    let label_x = right_edge - 150.0;
    let mut meta: Vec<(String, String, Rgb)> = vec![
        ("Number".into(), inv.number.clone(), INK),
        ("Date".into(), style.format(inv.issued), INK),
        ("Due".into(), style.format(inv.due), INK),
    ];
    match inv.status {
        Status::Paid(d) => meta.push(("Paid".into(), style.format(d), GREEN)),
        Status::Void => meta.push(("Status".into(), "Void".into(), MUTED)),
        Status::Unpaid => {}
    }
    for (label, value, color) in &meta {
        w.text(label_x, ry, 9.5, Weight::Regular, MUTED, label);
        w.right(right_edge, ry, 9.5, Weight::Regular, *color, value);
        ry += 14.0;
    }

    // ---- bill to
    let mut y = left_bottom.max(ry) + 30.0;
    w.text(M, y, 9.0, Weight::Regular, MUTED, "Bill to");
    y += 16.0;
    w.text(M, y, 10.5, Weight::Semibold, INK, inv.to.name.trim());
    y += 14.5;
    for l in nonempty_lines(&inv.to.address) {
        w.text(M, y, 9.5, Weight::Regular, INK, l);
        y += 13.5;
    }
    if !inv.to.reference.trim().is_empty() {
        w.text(
            M,
            y,
            9.5,
            Weight::Regular,
            MUTED,
            &format!("Reference {}", inv.to.reference.trim()),
        );
        y += 13.5;
    }
    w.y = y + 26.0;

    // ---- charges
    let has_dates = inv.lines.iter().any(|l| l.date != LineDate::None);
    let has_qty = inv.lines.iter().any(|l| (l.qty - 1.0).abs() > 1e-9);
    let amount_w = 72.0;
    let mut x_end = right_edge - amount_w - 14.0;
    let (qty, price) = if has_qty {
        let price = x_end;
        x_end -= 86.0;
        let qty = x_end;
        x_end -= 46.0;
        (Some(qty), Some(price))
    } else {
        (None, None)
    };
    let date = has_dates.then_some((M, 118.0));
    let desc_x = if has_dates { M + 118.0 } else { M };
    let cols = Cols {
        date,
        desc: (desc_x, x_end - desc_x),
        qty,
        price,
        amount: right_edge,
    };

    let header = |w: &mut Writer, cols: &Cols| {
        let y = w.y;
        if let Some((x, _)) = cols.date {
            w.text(x, y, 9.0, Weight::Regular, MUTED, "Date");
        }
        w.text(cols.desc.0, y, 9.0, Weight::Regular, MUTED, "Description");
        if let Some(x) = cols.qty {
            w.right(x, y, 9.0, Weight::Regular, MUTED, "Qty");
        }
        if let Some(x) = cols.price {
            w.right(x, y, 9.0, Weight::Regular, MUTED, "Price");
        }
        w.right(cols.amount, y, 9.0, Weight::Regular, MUTED, "Amount");
        w.rule(M, right_edge, y + 7.0, 0.8, INK);
        w.y = y + 7.0;
    };
    header(&mut w, &cols);

    for line in &inv.lines {
        let desc = if line.description.trim().is_empty() {
            "-".to_string()
        } else {
            line.description.trim().to_string()
        };
        let wrapped = wrap(&desc, 10.0, Weight::Regular, cols.desc.1);
        let h = 10.0 + 14.0 * wrapped.len() as f32 + 6.0;
        if w.room(h) {
            header(&mut w, &cols);
        }
        let base = w.y + 20.0;
        if let (Some((x, _)), LineDate::Fixed(d)) = (cols.date, line.date) {
            w.text(x, base, 10.0, Weight::Regular, INK, &style.format(d));
        }
        for (i, l) in wrapped.iter().enumerate() {
            w.text(
                cols.desc.0,
                base + 14.0 * i as f32,
                10.0,
                Weight::Regular,
                INK,
                l,
            );
        }
        if let Some(x) = cols.qty {
            w.right(x, base, 10.0, Weight::Regular, INK, &format_qty(line.qty));
        }
        if let Some(x) = cols.price {
            w.right(x, base, 10.0, Weight::Regular, INK, &money(line.unit));
        }
        w.right(
            cols.amount,
            base,
            10.0,
            Weight::Regular,
            INK,
            &money(line.amount()),
        );
        w.y = base + 14.0 * (wrapped.len() as f32 - 1.0) + 10.0;
        w.rule(M, right_edge, w.y, 0.5, RULE);
    }

    // ---- totals
    let t = inv.totals();
    let tax_name = if from.tax_label.trim().is_empty() {
        "Tax".to_string()
    } else {
        from.tax_label.trim().to_string()
    };
    let rate = format_percent(inv.tax_rate);
    let mut rows: Vec<(String, String)> = Vec::new();
    match inv.tax {
        TaxMode::None => {}
        TaxMode::Added => {
            rows.push(("Subtotal".into(), money(t.subtotal)));
            rows.push((format!("{tax_name} {rate}"), money(t.tax)));
        }
        TaxMode::Included => {}
    }
    w.room(30.0 + rows.len() as f32 * 16.0 + 40.0);
    let label_right = right_edge - 110.0;
    let mut y = w.y + 22.0;
    for (label, value) in &rows {
        w.right(label_right, y, 10.0, Weight::Regular, MUTED, label);
        w.right(right_edge, y, 10.0, Weight::Regular, INK, value);
        y += 16.0;
    }
    if !rows.is_empty() {
        w.rule(label_right - 120.0, right_edge, y - 9.0, 0.8, INK);
        y += 6.0;
    }
    let total_label = match inv.tax {
        TaxMode::Added => "Total".into(),
        TaxMode::Included => format!("Total incl. {tax_name}"),
        TaxMode::None => "Total".into(),
    };
    w.right(label_right, y, 12.0, Weight::Semibold, INK, &total_label);
    w.right(right_edge, y, 12.0, Weight::Semibold, INK, &money(t.total));
    if inv.tax == TaxMode::Included {
        y += 15.0;
        w.right(
            right_edge,
            y,
            9.0,
            Weight::Regular,
            MUTED,
            &format!("Includes {tax_name} {rate} of {}", money(t.tax)),
        );
    }
    w.y = y + 8.0;

    // ---- notes
    if !inv.notes.trim().is_empty() {
        let lines = wrap(inv.notes.trim(), 9.5, Weight::Regular, right_edge - M);
        w.room(30.0 + lines.len() as f32 * 13.5);
        let mut y = w.y + 30.0;
        for l in &lines {
            w.text(M, y, 9.5, Weight::Regular, INK, l);
            y += 13.5;
        }
        w.y = y - 13.5;
    }

    // ---- payment
    let mut pay: Vec<(String, String)> = Vec::new();
    if !from.bank_account.trim().is_empty() {
        pay.push(("Account name".into(), from.name.trim().to_string()));
        if !from.bank_name.trim().is_empty() {
            pay.push(("Bank".into(), from.bank_name.trim().to_string()));
        }
        pay.push(("Account".into(), from.bank_account.trim().to_string()));
        pay.push(("Reference".into(), inv.number.clone()));
    }
    let days = (inv.due - inv.issued).num_days();
    let due_line = if days > 0 {
        format!(
            "Please pay within {days} days, by {}.",
            style.format(inv.due)
        )
    } else {
        "Payment is due on receipt.".to_string()
    };
    let footer = wrap(from.footer.trim(), 9.0, Weight::Regular, right_edge - M);
    let need = 40.0 + pay.len() as f32 * 13.5 + 20.0 + footer.len() as f32 * 12.5;
    w.room(need);
    let mut y = w.y + 40.0;
    w.text(M, y, 9.0, Weight::Regular, MUTED, "Payment");
    y += 16.0;
    for (label, value) in &pay {
        w.text(M, y, 9.5, Weight::Regular, MUTED, label);
        w.text(M + 90.0, y, 9.5, Weight::Regular, INK, value);
        y += 13.5;
    }
    if !pay.is_empty() {
        y += 4.0;
    }
    w.text(M, y, 9.5, Weight::Regular, INK, &due_line);
    y += 13.5;
    if !footer.is_empty() {
        y += 10.0;
        for l in &footer {
            w.text(M, y, 9.0, Weight::Regular, MUTED, l);
            y += 12.5;
        }
    }

    // ---- page numbers, only when there is more than one page
    let n = w.pages.len();
    if n > 1 {
        for (i, p) in w.pages.iter_mut().enumerate() {
            let label = format!("Invoice {} · page {} of {n}", inv.number, i + 1);
            let x = right_edge - width(&label, 8.5, Weight::Regular);
            p.items.push(Item::Text {
                x,
                y: PAGE_H - 30.0,
                size: 8.5,
                weight: Weight::Regular,
                color: MUTED,
                text: label,
            });
        }
    }
    w.pages
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Client, Identity, Line};
    use chrono::NaiveDate;

    pub fn sample(lines: usize) -> Invoice {
        let d = NaiveDate::from_ymd_opt(2026, 11, 17).unwrap();
        Invoice {
            number: "0013".into(),
            issued: d,
            due: d + chrono::Days::new(14),
            from: Identity {
                name: "Sam Example".into(),
                address: "1 Example Street\nSomewhere 1010".into(),
                bank_name: "Bank".into(),
                bank_account: "00-0000-0000000-00".into(),
                ..Default::default()
            },
            to: Client {
                name: "A Client Ltd".into(),
                address: "PO Box 1\nTown".into(),
                ..Default::default()
            },
            lines: (0..lines)
                .map(|i| Line {
                    description: format!("Charge number {i} with a fairly long description that has to wrap onto a second line on the page"),
                    date: LineDate::Fixed(d),
                    qty: 1.0 + (i % 3) as f64,
                    unit: 10000,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn widths_scale() {
        let a = width("Invoice", 10.0, Weight::Regular);
        let b = width("Invoice", 20.0, Weight::Regular);
        assert!(a > 20.0 && a < 60.0, "{a}");
        assert!((b - 2.0 * a).abs() < 0.01);
    }

    #[test]
    fn wraps_words() {
        let l = wrap("one two three four five six", 10.0, Weight::Regular, 60.0);
        assert!(l.len() > 1);
        assert!(l.iter().all(|x| width(x, 10.0, Weight::Regular) <= 60.0));
        assert_eq!(wrap("a\nb", 10.0, Weight::Regular, 100.0), vec!["a", "b"]);
        let long = wrap(&"x".repeat(200), 10.0, Weight::Regular, 50.0);
        assert!(long.len() > 3);
    }

    #[test]
    fn short_invoice_is_one_page() {
        assert_eq!(layout(&sample(3)).len(), 1);
    }

    #[test]
    fn long_invoice_breaks_pages() {
        let pages = layout(&sample(60));
        assert!(pages.len() > 1);
        for p in &pages {
            for it in &p.items {
                if let Item::Text { y, .. } = it {
                    assert!(*y < PAGE_H - 20.0);
                }
            }
        }
    }
}
