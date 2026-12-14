//! Everything Chit stores: who you are, who you bill, the jobs you bill for and
//! the invoices made from them. Money is kept in cents so sums never drift.

use chrono::{Datelike, Days, Months, NaiveDate};
use serde::{Deserialize, Serialize};

pub type Cents = i64;

pub const DATA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Data {
    pub version: u32,
    pub next_id: u64,
    pub identities: Vec<Identity>,
    pub clients: Vec<Client>,
    pub jobs: Vec<Job>,
    pub invoices: Vec<Invoice>,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            version: DATA_VERSION,
            next_id: 1,
            identities: Vec::new(),
            clients: Vec::new(),
            jobs: Vec::new(),
            invoices: Vec::new(),
        }
    }
}

impl Data {
    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn identity(&self, id: u64) -> Option<&Identity> {
        self.identities.iter().find(|i| i.id == id)
    }

    pub fn client(&self, id: u64) -> Option<&Client> {
        self.clients.iter().find(|c| c.id == id)
    }

    /// Jobs that repeat and whose next date has come.
    pub fn ready_jobs(&self, today: NaiveDate) -> Vec<u64> {
        self.jobs
            .iter()
            .filter(|j| !j.archived && j.is_ready(today))
            .map(|j| j.id)
            .collect()
    }
}

// ------------------------------------------------------------------ identity

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Identity {
    pub id: u64,
    /// The name on the invoice and the bank account.
    pub name: String,
    /// Optional trading name, shown above the address.
    pub business: String,
    pub address: String,
    pub phone: String,
    pub email: String,
    /// GST, VAT or ABN number. Printed when set.
    pub tax_id: String,
    pub bank_name: String,
    pub bank_account: String,
    /// Free text printed at the bottom of every invoice.
    pub footer: String,
    pub currency: String,
    pub tax_label: String,
    pub due_days: u32,
    pub next_number: u32,
    pub number_prefix: String,
    pub number_digits: u8,
    pub date_style: DateStyle,
    /// File name for saved PDFs, with {tokens}. See `file_name`.
    pub file_name: String,
    /// Folder for PDFs. Empty means the "Invoices" folder in the data folder.
    pub folder: String,
}

impl Default for Identity {
    fn default() -> Self {
        Identity {
            id: 0,
            name: String::new(),
            business: String::new(),
            address: String::new(),
            phone: String::new(),
            email: String::new(),
            tax_id: String::new(),
            bank_name: String::new(),
            bank_account: String::new(),
            footer: String::new(),
            currency: "$".into(),
            tax_label: "GST".into(),
            due_days: 14,
            next_number: 1,
            number_prefix: String::new(),
            number_digits: 4,
            date_style: DateStyle::Long,
            file_name: "Invoice {number} {client}".into(),
            folder: String::new(),
        }
    }
}

impl Identity {
    pub fn label(&self) -> &str {
        if !self.business.trim().is_empty() {
            self.business.trim()
        } else if !self.name.trim().is_empty() {
            self.name.trim()
        } else {
            "Untitled"
        }
    }

    pub fn format_number(&self, n: u32) -> String {
        format!(
            "{}{:0width$}",
            self.number_prefix,
            n,
            width = self.number_digits.clamp(1, 9) as usize
        )
    }

    /// Moves `next_number` past a number just used, when it ends in digits
    /// at or above it. Hand-typed numbers below it leave the count alone.
    pub fn note_used(&mut self, number: &str) {
        let digits: String = number
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if let Ok(n) = digits.parse::<u32>()
            && n >= self.next_number
        {
            self.next_number = n.saturating_add(1);
        }
    }

    pub fn money(&self, cents: Cents) -> String {
        format_money(&self.currency, cents)
    }
}

// -------------------------------------------------------------------- client

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Client {
    pub id: u64,
    pub name: String,
    pub address: String,
    pub email: String,
    /// Their reference or order number, printed under their address.
    pub reference: String,
}

impl Client {
    pub fn label(&self) -> &str {
        let n = self.name.trim();
        if n.is_empty() { "Untitled" } else { n }
    }
}

// ----------------------------------------------------------------------- job

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TaxMode {
    /// No tax line.
    #[default]
    None,
    /// Prices are before tax; tax is added on top.
    Added,
    /// Prices already include tax; the tax part is shown.
    Included,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Never,
    Weekly,
    Fortnightly,
    Monthly,
    Quarterly,
    Yearly,
}

impl Repeat {
    pub const ALL: [Repeat; 6] = [
        Repeat::Never,
        Repeat::Weekly,
        Repeat::Fortnightly,
        Repeat::Monthly,
        Repeat::Quarterly,
        Repeat::Yearly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Never => "Doesn't repeat",
            Repeat::Weekly => "Every week",
            Repeat::Fortnightly => "Every 2 weeks",
            Repeat::Monthly => "Every month",
            Repeat::Quarterly => "Every 3 months",
            Repeat::Yearly => "Every year",
        }
    }

    /// The date one period after `d`. Monthly steps keep the day where the
    /// month allows it (31 Jan, then 28 Feb, then 28 Mar).
    pub fn step(self, d: NaiveDate) -> NaiveDate {
        match self {
            Repeat::Never => d,
            Repeat::Weekly => d + Days::new(7),
            Repeat::Fortnightly => d + Days::new(14),
            Repeat::Monthly => d.checked_add_months(Months::new(1)).unwrap_or(d),
            Repeat::Quarterly => d.checked_add_months(Months::new(3)).unwrap_or(d),
            Repeat::Yearly => d.checked_add_months(Months::new(12)).unwrap_or(d),
        }
    }
}

/// What date a charge carries.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineDate {
    #[default]
    None,
    /// The invoice's own date.
    Invoice,
    /// Asked for each time an invoice is made.
    Ask,
    Fixed(NaiveDate),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Line {
    /// May hold {month}, {last month}, {next month} and {year}.
    pub description: String,
    pub date: LineDate,
    pub qty: f64,
    pub unit: Cents,
}

impl Default for Line {
    fn default() -> Self {
        Line {
            description: String::new(),
            date: LineDate::None,
            qty: 1.0,
            unit: 0,
        }
    }
}

impl Line {
    pub fn amount(&self) -> Cents {
        (self.qty * self.unit as f64).round() as Cents
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub identity: u64,
    pub client: u64,
    pub lines: Vec<Line>,
    pub tax: TaxMode,
    /// Percent, e.g. 15.0.
    pub tax_rate: f64,
    /// Printed under the charges.
    pub notes: String,
    pub repeat: Repeat,
    /// When the next invoice is due to be made (repeating jobs only).
    pub next_date: Option<NaiveDate>,
    /// Make the invoice without asking when Chit opens on or after `next_date`.
    pub auto_make: bool,
    pub archived: bool,
}

impl Default for Job {
    fn default() -> Self {
        Job {
            id: 0,
            name: String::new(),
            identity: 0,
            client: 0,
            lines: vec![Line::default()],
            tax: TaxMode::None,
            tax_rate: 15.0,
            notes: String::new(),
            repeat: Repeat::Never,
            next_date: None,
            auto_make: false,
            archived: false,
        }
    }
}

impl Job {
    pub fn label(&self) -> &str {
        let n = self.name.trim();
        if n.is_empty() { "Untitled job" } else { n }
    }

    pub fn is_ready(&self, today: NaiveDate) -> bool {
        self.repeat != Repeat::Never && self.next_date.is_some_and(|d| d <= today)
    }

    /// Moves `next_date` past `today` after an invoice was made.
    pub fn advance(&mut self, today: NaiveDate) {
        if self.repeat == Repeat::Never {
            return;
        }
        let mut d = self.next_date.unwrap_or(today);
        let mut guard = 0;
        while d <= today && guard < 1000 {
            d = self.repeat.step(d);
            guard += 1;
        }
        self.next_date = Some(d);
    }
}

// ------------------------------------------------------------------- invoice

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Unpaid,
    Paid(NaiveDate),
    Void,
}

/// A made invoice. It keeps its own copy of who it was from and to, so later
/// edits to an identity or client don't change invoices already sent.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Invoice {
    pub id: u64,
    pub number: String,
    pub job: Option<u64>,
    pub job_name: String,
    pub issued: NaiveDate,
    pub due: NaiveDate,
    pub from: Identity,
    pub to: Client,
    /// Dates are resolved: only `None` or `Fixed`.
    pub lines: Vec<Line>,
    pub tax: TaxMode,
    pub tax_rate: f64,
    pub notes: String,
    pub status: Status,
    /// Where the PDF was saved.
    pub pdf: String,
    /// Changed since the PDF was saved.
    pub stale: bool,
}

impl Invoice {
    pub fn totals(&self) -> Totals {
        totals(&self.lines, self.tax, self.tax_rate)
    }
}

// -------------------------------------------------------------------- totals

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Totals {
    pub subtotal: Cents,
    pub tax: Cents,
    pub total: Cents,
}

pub fn totals(lines: &[Line], mode: TaxMode, rate: f64) -> Totals {
    let subtotal: Cents = lines.iter().map(Line::amount).sum();
    let r = rate / 100.0;
    match mode {
        TaxMode::None => Totals {
            subtotal,
            tax: 0,
            total: subtotal,
        },
        TaxMode::Added => {
            let tax = (subtotal as f64 * r).round() as Cents;
            Totals {
                subtotal,
                tax,
                total: subtotal + tax,
            }
        }
        TaxMode::Included => {
            let tax = (subtotal as f64 - subtotal as f64 / (1.0 + r)).round() as Cents;
            Totals {
                subtotal,
                tax,
                total: subtotal,
            }
        }
    }
}

// ------------------------------------------------------------- formatting

/// "$1,234.56", "-$5.00".
pub fn format_money(symbol: &str, cents: Cents) -> String {
    let neg = cents < 0;
    let c = cents.unsigned_abs();
    let whole = (c / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!(
        "{}{}{}.{:02}",
        if neg { "-" } else { "" },
        symbol,
        grouped,
        c % 100
    )
}

/// Reads "1,234.5", "$12", "12.345" (rounded) into cents.
pub fn parse_money(s: &str) -> Option<Cents> {
    let t: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if t.is_empty() || t == "-" || t == "." {
        return None;
    }
    let v: f64 = t.parse().ok()?;
    Some((v * 100.0).round() as Cents)
}

/// "1", "1.5", "0.25".
pub fn format_qty(q: f64) -> String {
    let s = format!("{q:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn format_percent(p: f64) -> String {
    format!("{}%", format_qty(p))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DateStyle {
    /// 17 November 2026
    #[default]
    Long,
    /// 17th of November 2026
    Ordinal,
    /// 17 Nov 2026
    Medium,
    /// 17/11/2026
    DayFirst,
    /// 11/17/2026
    MonthFirst,
    /// 2026-11-17
    Iso,
}

impl DateStyle {
    pub const ALL: [DateStyle; 6] = [
        DateStyle::Long,
        DateStyle::Ordinal,
        DateStyle::Medium,
        DateStyle::DayFirst,
        DateStyle::MonthFirst,
        DateStyle::Iso,
    ];

    pub fn format(self, d: NaiveDate) -> String {
        match self {
            DateStyle::Long => d.format("%-d %B %Y").to_string(),
            DateStyle::Ordinal => format!("{} of {}", ordinal(d.day()), d.format("%B %Y")),
            DateStyle::Medium => d.format("%-d %b %Y").to_string(),
            DateStyle::DayFirst => d.format("%d/%m/%Y").to_string(),
            DateStyle::MonthFirst => d.format("%m/%d/%Y").to_string(),
            DateStyle::Iso => d.format("%Y-%m-%d").to_string(),
        }
    }
}

pub fn ordinal(n: u32) -> String {
    let suffix = if (11..=13).contains(&(n % 100)) {
        "th"
    } else {
        match n % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    format!("{n}{suffix}")
}

/// Fills {month}, {last month}, {next month} and {year} from the invoice date.
pub fn fill_tokens(text: &str, issued: NaiveDate) -> String {
    let month = |d: NaiveDate| d.format("%B").to_string();
    let last = issued.checked_sub_months(Months::new(1)).unwrap_or(issued);
    let next = issued.checked_add_months(Months::new(1)).unwrap_or(issued);
    text.replace("{month}", &month(issued))
        .replace("{last month}", &month(last))
        .replace("{next month}", &month(next))
        .replace("{year}", &issued.year().to_string())
        .replace("{last year}", &(issued.year() - 1).to_string())
}

/// The PDF's file name from the identity's pattern, without the extension.
/// Tokens: {number} {job} {client} {date} (2026-11-17) {dd} {mm} {yy} {yyyy}.
pub fn file_name(pattern: &str, inv: &Invoice) -> String {
    let d = inv.issued;
    let pattern = if pattern.trim().is_empty() {
        "Invoice {number}"
    } else {
        pattern
    };
    let raw = pattern
        .replace("{number}", &inv.number)
        .replace("{job}", &inv.job_name)
        .replace("{client}", inv.to.label())
        .replace("{date}", &d.format("%Y-%m-%d").to_string())
        .replace("{dd}", &d.format("%d").to_string())
        .replace("{mm}", &d.format("%m").to_string())
        .replace("{yyyy}", &d.format("%Y").to_string())
        .replace("{yy}", &d.format("%y").to_string());
    let clean: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let clean = clean.trim().trim_matches('.').trim().to_string();
    if clean.is_empty() {
        format!("Invoice {}", inv.number)
    } else {
        clean
    }
}

// ----------------------------------------------------------- making invoices

/// Builds an invoice from a job. `asked` holds a date for each line whose
/// date is `Ask`, in line order. Does not touch numbering or the job.
pub fn draft_invoice(
    data: &Data,
    job: &Job,
    number: String,
    issued: NaiveDate,
    due: NaiveDate,
    asked: &[NaiveDate],
) -> Invoice {
    let from = data.identity(job.identity).cloned().unwrap_or_default();
    let to = data.client(job.client).cloned().unwrap_or_default();
    let mut asked = asked.iter();
    let lines = job
        .lines
        .iter()
        .map(|l| Line {
            description: fill_tokens(&l.description, issued),
            date: match l.date {
                LineDate::None => LineDate::None,
                LineDate::Invoice => LineDate::Fixed(issued),
                LineDate::Ask => LineDate::Fixed(*asked.next().unwrap_or(&issued)),
                LineDate::Fixed(d) => LineDate::Fixed(d),
            },
            qty: l.qty,
            unit: l.unit,
        })
        .collect();
    Invoice {
        id: 0,
        number,
        job: Some(job.id),
        job_name: job.name.trim().to_string(),
        issued,
        due,
        from,
        to,
        lines,
        tax: job.tax,
        tax_rate: job.tax_rate,
        notes: fill_tokens(&job.notes, issued),
        status: Status::Unpaid,
        pdf: String::new(),
        stale: false,
    }
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn line(qty: f64, unit: Cents) -> Line {
        Line {
            qty,
            unit,
            ..Default::default()
        }
    }

    #[test]
    fn money_round_trips() {
        assert_eq!(format_money("$", 123456), "$1,234.56");
        assert_eq!(format_money("$", 5), "$0.05");
        assert_eq!(format_money("€", -10000), "-€100.00");
        assert_eq!(format_money("$", 100000000), "$1,000,000.00");
        assert_eq!(parse_money("$1,234.56"), Some(123456));
        assert_eq!(parse_money("12"), Some(1200));
        assert_eq!(parse_money("0.125"), Some(13));
        assert_eq!(parse_money(""), None);
        assert_eq!(parse_money("abc"), None);
    }

    #[test]
    fn tax_modes() {
        let lines = [line(1.0, 10000), line(2.5, 2000)];
        let t = totals(&lines, TaxMode::None, 15.0);
        assert_eq!((t.subtotal, t.tax, t.total), (15000, 0, 15000));
        let t = totals(&lines, TaxMode::Added, 15.0);
        assert_eq!((t.subtotal, t.tax, t.total), (15000, 2250, 17250));
        let t = totals(&[line(1.0, 11500)], TaxMode::Included, 15.0);
        assert_eq!((t.subtotal, t.tax, t.total), (11500, 1500, 11500));
    }

    #[test]
    fn quantities_round_to_cents() {
        assert_eq!(line(1.0 / 3.0, 100).amount(), 33);
        assert_eq!(line(0.5, 333).amount(), 167);
        assert_eq!(format_qty(1.0), "1");
        assert_eq!(format_qty(1.5), "1.5");
        assert_eq!(format_qty(0.125), "0.125");
    }

    #[test]
    fn numbers_are_padded() {
        let id = Identity::default();
        assert_eq!(id.format_number(14), "0014");
        let id = Identity {
            number_prefix: "INV-".into(),
            number_digits: 3,
            ..Default::default()
        };
        assert_eq!(id.format_number(7), "INV-007");
        assert_eq!(id.format_number(12345), "INV-12345");
        let mut id = Identity::default();
        id.note_used("0001");
        assert_eq!(id.next_number, 2);
        id.note_used("INV-0040");
        assert_eq!(id.next_number, 41);
        id.note_used("0005");
        assert_eq!(id.next_number, 41);
        id.note_used("draft");
        assert_eq!(id.next_number, 41);
    }

    #[test]
    fn dates() {
        assert_eq!(
            DateStyle::Ordinal.format(d(2026, 11, 8)),
            "8th of November 2026"
        );
        assert_eq!(DateStyle::Long.format(d(2026, 11, 17)), "17 November 2026");
        assert_eq!(DateStyle::DayFirst.format(d(2026, 1, 2)), "02/01/2026");
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(22), "22nd");
        assert_eq!(ordinal(103), "103rd");
    }

    #[test]
    fn tokens() {
        let t = fill_tokens("Cleaning, {last month} {year}", d(2026, 1, 5));
        assert_eq!(t, "Cleaning, December 2026");
        assert_eq!(fill_tokens("{next month}", d(2026, 12, 1)), "January");
    }

    #[test]
    fn repeat_steps() {
        assert_eq!(Repeat::Monthly.step(d(2026, 1, 31)), d(2026, 2, 28));
        assert_eq!(Repeat::Fortnightly.step(d(2026, 12, 25)), d(2027, 1, 8));
        let mut job = Job {
            repeat: Repeat::Monthly,
            next_date: Some(d(2026, 9, 8)),
            ..Default::default()
        };
        assert!(job.is_ready(d(2026, 11, 17)));
        job.advance(d(2026, 11, 17));
        assert_eq!(job.next_date, Some(d(2026, 12, 8)));
        assert!(!job.is_ready(d(2026, 11, 17)));
    }

    #[test]
    fn file_names() {
        let inv = Invoice {
            number: "0013".into(),
            job_name: "Stairwell cleaning".into(),
            issued: d(2026, 11, 17),
            to: Client {
                name: "A/B Ltd".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            file_name("INVOICE {job} #{number} {dd}-{mm}-{yy}", &inv),
            "INVOICE Stairwell cleaning #0013 17-11-26"
        );
        assert_eq!(
            file_name("Invoice {number} {client}", &inv),
            "Invoice 0013 A-B Ltd"
        );
        assert_eq!(file_name("", &inv), "Invoice 0013");
    }

    #[test]
    fn draft_resolves_dates() {
        let mut data = Data::default();
        let job = Job {
            id: 5,
            name: "Rent".into(),
            lines: vec![
                Line {
                    description: "Rent for {month}".into(),
                    date: LineDate::Invoice,
                    ..line(1.0, 50000)
                },
                Line {
                    date: LineDate::Ask,
                    ..line(1.0, 100)
                },
            ],
            ..Default::default()
        };
        data.jobs.push(job.clone());
        let inv = draft_invoice(
            &data,
            &job,
            "0001".into(),
            d(2026, 3, 1),
            d(2026, 3, 15),
            &[d(2026, 2, 20)],
        );
        assert_eq!(inv.lines[0].description, "Rent for March");
        assert_eq!(inv.lines[0].date, LineDate::Fixed(d(2026, 3, 1)));
        assert_eq!(inv.lines[1].date, LineDate::Fixed(d(2026, 2, 20)));
        assert_eq!(inv.totals().total, 50100);
    }
}
