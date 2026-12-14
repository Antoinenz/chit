//! The window: a sidebar with Jobs, Invoices, Clients and You, a list, and the
//! selected item with a live preview of the page.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use chrono::{Datelike, Days, NaiveDate};
use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Layout, RichText, Sense, TextEdit, Vec2,
};
use serde::{Deserialize, Serialize};

use crate::fonts::SEMIBOLD;
use crate::menu::{self, Cmd, MenuState, View};
use crate::model::{
    self, Client, Data, DateStyle, Identity, Invoice, Job, Line, LineDate, Repeat, Status, TaxMode,
    format_money, today,
};
use crate::{layout, pdf, preview, store, update};

pub const REPO_URL: &str = "https://github.com/Antoinenz/chit";

// ------------------------------------------------------------------ colours

const ACCENT: Color32 = Color32::from_rgb(46, 125, 91);
const AMBER: Color32 = Color32::from_rgb(196, 132, 36);
const RED: Color32 = Color32::from_rgb(200, 72, 60);

fn green(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(110, 190, 140)
    } else {
        ACCENT
    }
}

// --------------------------------------------------------------- settings

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    auto_update: bool,
    last_update_check: u64,
    skipped_version: String,
    preview: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            auto_update: true,
            last_update_check: 0,
            skipped_version: String::new(),
            preview: true,
        }
    }
}

enum Upd {
    Idle,
    Checking {
        manual: bool,
        rx: Receiver<Result<Option<update::Release>, String>>,
    },
    Available(update::Release),
    UpToDate,
    Installing {
        version: String,
        progress: Arc<update::Progress>,
        rx: Receiver<Result<(), String>>,
    },
    Failed(String),
}

#[derive(PartialEq, Clone, Copy)]
enum Filter {
    All,
    Unpaid,
    Paid,
}

struct MakeDialog {
    job: u64,
    number: String,
    issued: NaiveDate,
    due: NaiveDate,
    asked: Vec<NaiveDate>,
    open_after: bool,
}

struct Toast {
    text: String,
    undo: Option<Data>,
    open: Option<PathBuf>,
    until: f64,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct App {
    cfg: store::Config,
    dir: PathBuf,
    data: Data,
    saved_data: Data,
    load_error: Option<String>,
    save_error: Option<String>,
    pending_since: Option<f64>,
    prefs: Prefs,
    view: View,
    sel_job: Option<u64>,
    sel_invoice: Option<u64>,
    sel_client: Option<u64>,
    sel_identity: Option<u64>,
    search: String,
    focus_search: bool,
    filter: Filter,
    make: Option<MakeDialog>,
    toast: Option<Toast>,
    upd: Upd,
    upd_method: update::Method,
    show_notes: Option<update::Release>,
    show_about: bool,
    #[cfg(target_os = "macos")]
    native_menu: menu::NativeMenu,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let prefs: Prefs = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        let cfg = store::load_config();
        let dir = store::data_dir(&cfg);
        let (data, load_error) = match store::load(&dir) {
            Ok(d) => (d, None),
            Err(e) => (Data::default(), Some(e)),
        };
        let mut app = App {
            cfg,
            dir,
            saved_data: data.clone(),
            data,
            load_error,
            save_error: None,
            pending_since: None,
            prefs,
            view: View::Jobs,
            sel_job: None,
            sel_invoice: None,
            sel_client: None,
            sel_identity: None,
            search: String::new(),
            focus_search: false,
            filter: Filter::All,
            make: None,
            toast: None,
            upd: Upd::Idle,
            upd_method: update::method(),
            show_notes: None,
            show_about: false,
            #[cfg(target_os = "macos")]
            native_menu: menu::NativeMenu::install(&cc.egui_ctx),
        };
        app.sel_job = app.data.jobs.iter().find(|j| !j.archived).map(|j| j.id);
        app.sel_invoice = app.data.invoices.last().map(|i| i.id);
        app.sel_client = app.data.clients.first().map(|c| c.id);
        app.sel_identity = app.data.identities.first().map(|i| i.id);
        if app.data.identities.is_empty() {
            app.view = View::You;
        }
        // For screenshots and testing: CHIT_VIEW=invoices|clients|you.
        match std::env::var("CHIT_VIEW").as_deref() {
            Ok("invoices") => app.view = View::Invoices,
            Ok("clients") => app.view = View::Clients,
            Ok("you") => app.view = View::You,
            _ => {}
        }
        if app.load_error.is_none() {
            app.auto_make(&cc.egui_ctx);
        }
        if app.prefs.auto_update && now_secs().saturating_sub(app.prefs.last_update_check) > 86_400
        {
            app.start_update_check(&cc.egui_ctx, false);
        }
        app
    }

    // ------------------------------------------------------------- saving

    fn save_now(&mut self) {
        if self.load_error.is_some() {
            return; // never overwrite a file that failed to load
        }
        match store::save(&self.dir, &self.data) {
            Ok(()) => {
                self.saved_data = self.data.clone();
                self.save_error = None;
            }
            Err(e) => self.save_error = Some(e),
        }
        self.pending_since = None;
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if self.data == self.saved_data {
            self.pending_since = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let since = *self.pending_since.get_or_insert(now);
        let busy = ctx.input(|i| i.pointer.any_down());
        if now - since > 0.6 && !busy {
            self.save_now();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            undo: None,
            open: None,
            until: ctx.input(|i| i.time) + 5.0,
        });
    }

    // ---------------------------------------------------------- invoices

    fn next_number(&self, identity: u64) -> String {
        self.data
            .identity(identity)
            .map(|i| i.format_number(i.next_number))
            .unwrap_or_else(|| "0001".into())
    }

    fn open_make(&mut self, job_id: u64) {
        let Some(job) = self.data.jobs.iter().find(|j| j.id == job_id) else {
            return;
        };
        let issued = today();
        let due_days = self
            .data
            .identity(job.identity)
            .map(|i| i.due_days)
            .unwrap_or(14);
        let asks = job.lines.iter().filter(|l| l.date == LineDate::Ask).count();
        self.make = Some(MakeDialog {
            job: job_id,
            number: self.next_number(job.identity),
            issued,
            due: issued + Days::new(due_days as u64),
            asked: vec![issued; asks],
            open_after: false,
        });
    }

    /// Makes an invoice from a job, saves its PDF and moves the job on.
    fn make_invoice(
        &mut self,
        job_id: u64,
        number: String,
        issued: NaiveDate,
        due: NaiveDate,
        asked: &[NaiveDate],
    ) -> Result<(u64, PathBuf), String> {
        let job = self
            .data
            .jobs
            .iter()
            .find(|j| j.id == job_id)
            .cloned()
            .ok_or("That job no longer exists.")?;
        if self.data.identity(job.identity).is_none() {
            return Err("Pick who this job is from first.".into());
        }
        let mut inv = model::draft_invoice(&self.data, &job, number, issued, due, asked);
        let dir = store::pdf_dir(&self.dir, &inv.from.folder);
        let name = model::file_name(&inv.from.file_name, &inv);
        let path = store::free_pdf_path(&dir, &name, None);
        pdf::save(&inv, &path)?;
        inv.pdf = path.to_string_lossy().into_owned();
        inv.id = self.data.new_id();
        let id = inv.id;
        if let Some(ident) = self
            .data
            .identities
            .iter_mut()
            .find(|i| i.id == job.identity)
        {
            ident.note_used(&inv.number);
        }
        if let Some(j) = self.data.jobs.iter_mut().find(|j| j.id == job_id) {
            j.advance(today());
        }
        self.data.invoices.push(inv);
        Ok((id, path))
    }

    /// Makes invoices for repeating jobs set to make themselves.
    fn auto_make(&mut self, ctx: &egui::Context) {
        let t = today();
        let ids: Vec<u64> = self
            .data
            .jobs
            .iter()
            .filter(|j| !j.archived && j.auto_make && j.is_ready(t))
            .map(|j| j.id)
            .collect();
        let mut made = Vec::new();
        for id in ids {
            let Some(job) = self.data.jobs.iter().find(|j| j.id == id) else {
                continue;
            };
            let number = self.next_number(job.identity);
            let due_days = self
                .data
                .identity(job.identity)
                .map(|i| i.due_days)
                .unwrap_or(14);
            let asked = vec![t; job.lines.len()];
            match self.make_invoice(id, number, t, t + Days::new(due_days as u64), &asked) {
                Ok((inv, _)) => made.push(inv),
                Err(e) => self.save_error = Some(e),
            }
        }
        if !made.is_empty() {
            self.save_now();
            let numbers: Vec<String> = made
                .iter()
                .filter_map(|id| self.data.invoices.iter().find(|i| i.id == *id))
                .map(|i| i.number.clone())
                .collect();
            self.toast(
                ctx,
                if numbers.len() == 1 {
                    format!("Made invoice {} for you.", numbers[0])
                } else {
                    format!("Made invoices {} for you.", numbers.join(", "))
                },
            );
            self.sel_invoice = made.last().copied();
        }
    }

    fn save_pdf(&mut self, ctx: &egui::Context, id: u64) {
        let dir = self.dir.clone();
        let Some(inv) = self.data.invoices.iter_mut().find(|i| i.id == id) else {
            return;
        };
        let path = if inv.pdf.is_empty() {
            let d = store::pdf_dir(&dir, &inv.from.folder);
            store::free_pdf_path(&d, &model::file_name(&inv.from.file_name, inv), None)
        } else {
            PathBuf::from(&inv.pdf)
        };
        match pdf::save(inv, &path) {
            Ok(()) => {
                inv.pdf = path.to_string_lossy().into_owned();
                inv.stale = false;
                let n = inv.number.clone();
                self.toast(ctx, format!("Saved the PDF for invoice {n}."));
            }
            Err(e) => self.save_error = Some(e),
        }
    }

    fn set_status(&mut self, ctx: &egui::Context, id: u64, status: Status) {
        let Some(inv) = self.data.invoices.iter_mut().find(|i| i.id == id) else {
            return;
        };
        inv.status = status;
        // The PDF shows paid and void, so keep it in step.
        if !inv.pdf.is_empty() {
            let _ = pdf::save(inv, Path::new(&inv.pdf));
        }
        let _ = ctx;
    }

    fn export_csv(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("invoices.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        let esc = |s: &str| {
            if s.contains([',', '"', '\n']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        };
        let money = |c: i64| format!("{}.{:02}", c / 100, (c % 100).abs());
        let mut out =
            String::from("number,date,due,from,client,job,subtotal,tax,total,status,paid on,pdf\n");
        for inv in &self.data.invoices {
            let t = inv.totals();
            let (status, paid) = match inv.status {
                Status::Unpaid => ("unpaid", String::new()),
                Status::Paid(d) => ("paid", d.to_string()),
                Status::Void => ("void", String::new()),
            };
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{}\n",
                esc(&inv.number),
                inv.issued,
                inv.due,
                esc(inv.from.label()),
                esc(inv.to.label()),
                esc(&inv.job_name),
                money(t.subtotal),
                money(t.tax),
                money(t.total),
                status,
                paid,
                esc(&inv.pdf),
            ));
        }
        match std::fs::write(&path, out) {
            Ok(()) => self.toast(
                ctx,
                format!("Exported {} invoices.", self.data.invoices.len()),
            ),
            Err(e) => self.save_error = Some(format!("{}: {e}", path.display())),
        }
    }

    fn choose_data_folder(&mut self, ctx: &egui::Context) {
        let Some(dir) = rfd::FileDialog::new()
            .set_directory(&self.dir)
            .pick_folder()
        else {
            return;
        };
        if dir == self.dir {
            return;
        }
        if dir.join(store::FILE).exists() {
            match store::load(&dir) {
                Ok(d) => {
                    self.save_now();
                    self.data = d.clone();
                    self.saved_data = d;
                    self.load_error = None;
                    self.toast(ctx, "Opened the Chit file in that folder.");
                }
                Err(e) => {
                    self.save_error = Some(e);
                    return;
                }
            }
        } else {
            if let Err(e) = store::save(&dir, &self.data) {
                self.save_error = Some(e);
                return;
            }
            self.saved_data = self.data.clone();
            self.toast(
                ctx,
                "Moved your data there. The old file stays where it was.",
            );
        }
        self.dir = dir;
        self.cfg.data_dir = self.dir.to_string_lossy().into_owned();
        if let Err(e) = store::save_config(&self.cfg) {
            self.save_error = Some(e);
        }
        self.sel_job = None;
        self.sel_invoice = None;
        self.sel_client = None;
        self.sel_identity = self.data.identities.first().map(|i| i.id);
    }

    // ------------------------------------------------------------ new items

    fn new_identity(&mut self) {
        let id = self.data.new_id();
        let mut ident = Identity {
            id,
            ..Default::default()
        };
        if let Some(first) = self.data.identities.first() {
            ident.currency = first.currency.clone();
            ident.tax_label = first.tax_label.clone();
            ident.date_style = first.date_style;
        }
        self.data.identities.push(ident);
        self.sel_identity = Some(id);
        self.view = View::You;
    }

    fn new_client(&mut self) -> u64 {
        let id = self.data.new_id();
        self.data.clients.push(Client {
            id,
            ..Default::default()
        });
        self.sel_client = Some(id);
        id
    }

    fn new_job(&mut self) {
        let id = self.data.new_id();
        let identity = self.data.identities.first().map(|i| i.id).unwrap_or(0);
        let client = self.data.clients.first().map(|c| c.id).unwrap_or(0);
        self.data.jobs.push(Job {
            id,
            identity,
            client,
            ..Default::default()
        });
        self.sel_job = Some(id);
        self.view = View::Jobs;
    }

    fn duplicate(&mut self) {
        match self.view {
            View::Jobs => {
                if let Some(j) = self.selected_job().cloned() {
                    let id = self.data.new_id();
                    self.data.jobs.push(Job {
                        id,
                        name: format!("{} copy", j.name.trim()),
                        ..j
                    });
                    self.sel_job = Some(id);
                }
            }
            View::Invoices => {
                // A new job from an old invoice, to make the next one like it.
                if let Some(inv) = self.selected_invoice().cloned() {
                    let id = self.data.new_id();
                    let identity = inv.from.id;
                    let client = inv.to.id;
                    self.data.jobs.push(Job {
                        id,
                        name: if inv.job_name.is_empty() {
                            format!("Like invoice {}", inv.number)
                        } else {
                            inv.job_name.clone()
                        },
                        identity,
                        client,
                        lines: inv.lines.clone(),
                        tax: inv.tax,
                        tax_rate: inv.tax_rate,
                        notes: inv.notes.clone(),
                        ..Default::default()
                    });
                    self.sel_job = Some(id);
                    self.view = View::Jobs;
                }
            }
            View::Clients => {
                if let Some(c) = self.selected_client().cloned() {
                    let id = self.data.new_id();
                    self.data.clients.push(Client {
                        id,
                        name: format!("{} copy", c.name.trim()),
                        ..c
                    });
                    self.sel_client = Some(id);
                }
            }
            View::You => {
                if let Some(i) = self.selected_identity().cloned() {
                    let id = self.data.new_id();
                    self.data.identities.push(Identity {
                        id,
                        business: format!("{} copy", i.label()),
                        ..i
                    });
                    self.sel_identity = Some(id);
                }
            }
        }
    }

    fn delete_selected(&mut self, ctx: &egui::Context) {
        let before = self.data.clone();
        let what = match self.view {
            View::Jobs => self.sel_job.take().map(|id| {
                self.data.jobs.retain(|j| j.id != id);
                "Deleted the job."
            }),
            View::Invoices => self.sel_invoice.take().map(|id| {
                self.data.invoices.retain(|i| i.id != id);
                "Deleted the invoice. Its PDF is still in its folder."
            }),
            View::Clients => self.sel_client.take().map(|id| {
                self.data.clients.retain(|c| c.id != id);
                "Deleted the client."
            }),
            View::You => self.sel_identity.take().map(|id| {
                self.data.identities.retain(|i| i.id != id);
                "Deleted the identity."
            }),
        };
        if let Some(text) = what {
            self.toast = Some(Toast {
                text: text.into(),
                undo: Some(before),
                open: None,
                until: ctx.input(|i| i.time) + 8.0,
            });
        }
    }

    // ------------------------------------------------------------ selection

    fn selected_job(&self) -> Option<&Job> {
        self.sel_job
            .and_then(|id| self.data.jobs.iter().find(|j| j.id == id))
    }

    fn selected_invoice(&self) -> Option<&Invoice> {
        self.sel_invoice
            .and_then(|id| self.data.invoices.iter().find(|i| i.id == id))
    }

    fn selected_client(&self) -> Option<&Client> {
        self.sel_client
            .and_then(|id| self.data.clients.iter().find(|c| c.id == id))
    }

    fn selected_identity(&self) -> Option<&Identity> {
        self.sel_identity
            .and_then(|id| self.data.identities.iter().find(|i| i.id == id))
    }

    fn current_pdf(&self) -> Option<PathBuf> {
        if self.view != View::Invoices {
            return None;
        }
        self.selected_invoice()
            .filter(|i| !i.pdf.is_empty())
            .map(|i| PathBuf::from(&i.pdf))
            .filter(|p| p.exists())
    }

    fn menu_state(&self) -> MenuState {
        let inv = (self.view == View::Invoices)
            .then(|| self.selected_invoice())
            .flatten();
        let job_ok = self
            .selected_job()
            .is_some_and(|j| self.data.identity(j.identity).is_some());
        MenuState {
            view: self.view,
            can_make: self.view == View::Jobs && job_ok && self.make.is_none(),
            has_pdf: self.current_pdf().is_some(),
            invoice: inv.is_some(),
            paid: inv.is_some_and(|i| matches!(i.status, Status::Paid(_))),
            void: inv.is_some_and(|i| i.status == Status::Void),
            selected: match self.view {
                View::Jobs => self.sel_job.is_some(),
                View::Invoices => inv.is_some(),
                View::Clients => self.sel_client.is_some(),
                View::You => self.sel_identity.is_some(),
            },
            can_duplicate: match self.view {
                View::Jobs => self.selected_job().is_some(),
                View::Invoices => inv.is_some(),
                View::Clients => self.selected_client().is_some(),
                View::You => self.selected_identity().is_some(),
            },
            preview: self.prefs.preview,
            auto_update: self.prefs.auto_update,
            checking: matches!(self.upd, Upd::Checking { .. } | Upd::Installing { .. }),
        }
    }

    fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let s = self.menu_state();
        match cmd {
            Cmd::NewJob => self.new_job(),
            Cmd::NewClient => {
                self.new_client();
                self.view = View::Clients;
            }
            Cmd::NewIdentity => self.new_identity(),
            Cmd::MakeInvoice if s.can_make => {
                if let Some(id) = self.sel_job {
                    self.open_make(id);
                }
            }
            Cmd::OpenPdf => {
                if let Some(p) = self.current_pdf() {
                    open_path(&p.to_string_lossy());
                }
            }
            Cmd::RevealPdf => {
                if let Some(p) = self.current_pdf() {
                    reveal(&p);
                }
            }
            Cmd::SavePdf if s.invoice => {
                if let Some(id) = self.sel_invoice {
                    self.save_pdf(ctx, id);
                }
            }
            Cmd::ExportCsv => self.export_csv(ctx),
            Cmd::ChooseDataFolder => self.choose_data_folder(ctx),
            Cmd::ShowDataFolder => {
                let _ = std::fs::create_dir_all(&self.dir);
                open_path(&self.dir.to_string_lossy());
            }
            Cmd::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::ShowJobs => self.view = View::Jobs,
            Cmd::ShowInvoices => self.view = View::Invoices,
            Cmd::ShowClients => self.view = View::Clients,
            Cmd::ShowYou => self.view = View::You,
            Cmd::TogglePreview => self.prefs.preview = !self.prefs.preview,
            Cmd::Find => {
                self.view = View::Invoices;
                self.focus_search = true;
            }
            Cmd::Delete if s.selected => {
                let typing = ctx.memory(|m| m.focused().is_some());
                if !typing {
                    self.delete_selected(ctx);
                }
            }
            Cmd::Duplicate if s.can_duplicate => self.duplicate(),
            Cmd::MarkPaid if s.invoice => {
                if let Some(id) = self.sel_invoice {
                    self.set_status(ctx, id, Status::Paid(today()));
                }
            }
            Cmd::MarkUnpaid if s.invoice => {
                if let Some(id) = self.sel_invoice {
                    self.set_status(ctx, id, Status::Unpaid);
                }
            }
            Cmd::MarkVoid if s.invoice => {
                if let Some(id) = self.sel_invoice {
                    self.set_status(ctx, id, Status::Void);
                }
            }
            Cmd::About => self.show_about = true,
            Cmd::Website => open_path(REPO_URL),
            Cmd::ReportProblem => open_path(&format!("{REPO_URL}/issues/new")),
            Cmd::CheckUpdates => self.start_update_check(ctx, true),
            Cmd::ToggleAutoUpdate => self.prefs.auto_update = !self.prefs.auto_update,
            _ => {}
        }
    }

    // -------------------------------------------------------------- updates

    fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(self.upd, Upd::Checking { .. } | Upd::Installing { .. }) {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(update::check());
            ctx.request_repaint();
        });
        self.upd = Upd::Checking { manual, rx };
    }

    fn start_update_install(&mut self, ctx: &egui::Context, rel: update::Release) {
        self.save_now();
        let progress = Arc::new(update::Progress::new());
        let (tx, rx) = channel();
        let (p, m, c) = (progress.clone(), self.upd_method.clone(), ctx.clone());
        let version = rel.version.clone();
        thread::spawn(move || {
            let _ = tx.send(update::install(&rel, &m, &p, true));
            c.request_repaint();
        });
        self.upd = Upd::Installing {
            version,
            progress,
            rx,
        };
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        match &self.upd {
            Upd::Checking { manual, rx } => match rx.try_recv() {
                Ok(result) => {
                    let manual = *manual;
                    if result.is_ok() {
                        self.prefs.last_update_check = now_secs();
                    }
                    self.upd = match result {
                        Ok(Some(rel)) if manual || rel.version != self.prefs.skipped_version => {
                            Upd::Available(rel)
                        }
                        Ok(None) if manual => Upd::UpToDate,
                        Err(e) if manual => Upd::Failed(e),
                        _ => Upd::Idle,
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.upd = Upd::Idle,
            },
            Upd::Installing { rx, .. } => match rx.try_recv() {
                Ok(Ok(())) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Ok(Err(e)) => self.upd = Upd::Failed(e),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100))
                }
                Err(_) => self.upd = Upd::Idle,
            },
            _ => {}
        }
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut next: Option<Upd> = None;
        let mut install: Option<update::Release> = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| match &self.upd {
            Upd::Checking { manual: true, .. } => {
                ui.spinner();
                ui.label("Checking for updates…");
            }
            Upd::Available(rel) => {
                ui.label(RichText::new(format!("Chit {} is out", rel.version)).strong());
                ui.label(RichText::new(format!("You have {}.", update::current_version())).weak());
                if ui.button("What's new").clicked() {
                    self.show_notes = Some(rel.clone());
                }
                if self.upd_method.automatic() {
                    if ui
                        .button(RichText::new("Update and restart").strong())
                        .clicked()
                    {
                        install = Some(rel.clone());
                    }
                } else {
                    if let update::Method::Manual(reason) = &self.upd_method {
                        ui.label(RichText::new(reason).weak());
                    }
                    if ui.button("Download…").clicked() {
                        open_path(&rel.page);
                    }
                }
                if ui.button("Skip this version").clicked() {
                    self.prefs.skipped_version = rel.version.clone();
                    next = Some(Upd::Idle);
                }
                if ui.button("Later").clicked() {
                    next = Some(Upd::Idle);
                }
            }
            Upd::Installing {
                version, progress, ..
            } => {
                let done = progress.done.load(Ordering::Relaxed);
                let total = progress.total.load(Ordering::Relaxed);
                ui.label(format!("Updating to {version}…"));
                ui.add(
                    egui::ProgressBar::new(if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    })
                    .desired_width(220.0)
                    .text(format!("{:.1} MB", done as f64 / 1e6)),
                );
            }
            Upd::UpToDate => {
                ui.label(format!(
                    "You have the latest version, {}.",
                    update::current_version()
                ));
                if ui.button("OK").clicked() {
                    next = Some(Upd::Idle);
                }
            }
            Upd::Failed(e) => {
                ui.label(RichText::new(format!("Update failed. {e}")).color(RED));
                if ui.button("Try again").clicked() {
                    next = Some(Upd::Idle);
                    self.start_update_check(&ctx, true);
                }
                if ui.button("Dismiss").clicked() {
                    next = Some(Upd::Idle);
                }
            }
            _ => {}
        });
        ui.add_space(4.0);
        if let Some(rel) = install {
            self.start_update_install(&ctx, rel);
        } else if let Some(n) = next
            && !matches!(self.upd, Upd::Checking { .. })
        {
            self.upd = n;
        }
    }
}

// ===================================================================== frame

impl eframe::App for App {
    #[cfg(target_os = "macos")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        raw_input.events.extend(self.native_menu.edit_events());
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.prefs);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.data != self.saved_data {
            self.save_now();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        self.poll_update(ctx);

        let state = self.menu_state();
        #[allow(unused_mut)]
        let mut cmds = menu::shortcuts(ctx, &state);
        #[cfg(target_os = "macos")]
        {
            self.native_menu.sync(&state);
            cmds.extend(self.native_menu.commands());
        }
        #[cfg(not(target_os = "macos"))]
        egui::Panel::top("menu").show(ui, |ui| {
            cmds.extend(menu::menu_bar(ui, &state));
        });
        for c in cmds {
            self.run(ctx, c);
        }

        let banner = match &self.upd {
            Upd::Idle => false,
            Upd::Checking { manual, .. } => *manual,
            _ => true,
        };
        if banner {
            egui::Panel::top("update").show(ui, |ui| self.update_banner(ui));
        }
        if let Some(e) = self.load_error.clone() {
            egui::Panel::top("load-error").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(e).color(RED));
                    ui.label("Chit won't save until this is fixed, so nothing gets lost.");
                    if ui.button("Show data folder").clicked() {
                        open_path(&self.dir.to_string_lossy());
                    }
                });
                ui.add_space(4.0);
            });
        }
        if let Some(e) = self.save_error.clone() {
            egui::Panel::top("save-error").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(e).color(RED));
                    if ui.button("Dismiss").clicked() {
                        self.save_error = None;
                    }
                });
                ui.add_space(4.0);
            });
        }

        self.sidebar(ui);
        self.list(ui);
        if self.prefs.preview {
            self.preview_panel(ui);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(14.0);
                    let w = (ui.available_width() - 44.0).clamp(200.0, 760.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(22.0);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.set_max_width(w);
                            self.detail(ui);
                        });
                    });
                    ui.add_space(24.0);
                });
        });

        self.make_window(ctx);
        self.toast_area(ctx);
        self.notes_window(ctx);
        self.about_window(ctx);
        self.autosave(ctx);

        // Tick over at midnight so due dates and "ready" stay true.
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
    }
}

// ================================================================ panels

impl App {
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let t = today();
        let ready = self.data.ready_jobs(t).len();
        let unpaid: Vec<&Invoice> = self
            .data
            .invoices
            .iter()
            .filter(|i| i.status == Status::Unpaid)
            .collect();
        let overdue = unpaid.iter().filter(|i| i.due < t).count();
        let bg = if ui.visuals().dark_mode {
            Color32::from_gray(30)
        } else {
            Color32::from_rgb(243, 243, 240)
        };
        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(184.0)
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::symmetric(10, 14)),
            )
            .show(ui, |ui| {
                let items = [
                    (
                        View::Jobs,
                        "Jobs",
                        (ready > 0).then(|| format!("{ready} ready")),
                    ),
                    (
                        View::Invoices,
                        "Invoices",
                        if overdue > 0 {
                            Some(format!("{overdue} late"))
                        } else if !unpaid.is_empty() {
                            Some(format!("{} unpaid", unpaid.len()))
                        } else {
                            None
                        },
                    ),
                    (View::Clients, "Clients", None),
                    (View::You, "You", None),
                ];
                for (view, label, badge) in items {
                    let selected = self.view == view;
                    let (rect, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    if selected || resp.hovered() {
                        let fill = if selected {
                            ui.visuals().selection.bg_fill.gamma_multiply(0.35)
                        } else {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        };
                        ui.painter().rect_filled(rect, 6.0, fill);
                    }
                    let color = ui.visuals().text_color();
                    ui.painter().text(
                        rect.left_center() + Vec2::new(10.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        label,
                        FontId::new(
                            14.0,
                            if selected {
                                FontFamily::Name(SEMIBOLD.into())
                            } else {
                                FontFamily::Proportional
                            },
                        ),
                        color,
                    );
                    if let Some(b) = badge {
                        let c = if view == View::Invoices && overdue > 0 {
                            AMBER
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        ui.painter().text(
                            rect.right_center() - Vec2::new(10.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            b,
                            FontId::proportional(12.0),
                            c,
                        );
                    }
                    if resp.clicked() {
                        self.view = view;
                    }
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(format!("Chit {}", update::current_version()))
                            .small()
                            .weak(),
                    );
                    ui.add_space(10.0);
                    let sym = self
                        .data
                        .identities
                        .first()
                        .map(|i| i.currency.clone())
                        .unwrap_or_else(|| "$".into());
                    let owed: i64 = unpaid.iter().map(|i| i.totals().total).sum();
                    let year: i64 = self
                        .data
                        .invoices
                        .iter()
                        .filter(|i| i.status != Status::Void && i.issued.year() == t.year())
                        .map(|i| i.totals().total)
                        .sum();
                    stat(
                        ui,
                        &format!("Billed in {}", t.year()),
                        &format_money(&sym, year),
                    );
                    ui.add_space(6.0);
                    stat(ui, "Owed to you", &format_money(&sym, owed));
                });
            });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("list")
            .resizable(true)
            .default_size(270.0)
            .size_range(220.0..=420.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(egui::Margin::symmetric(8, 12)),
            )
            .show(ui, |ui| {
                let (title, new_label) = match self.view {
                    View::Jobs => ("Jobs", "New job"),
                    View::Invoices => ("Invoices", ""),
                    View::Clients => ("Clients", "New client"),
                    View::You => ("You", "New identity"),
                };
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(heading(title, 17.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !new_label.is_empty() && ui.button(new_label).clicked() {
                            match self.view {
                                View::Jobs => self.new_job(),
                                View::Clients => {
                                    self.new_client();
                                }
                                View::You => self.new_identity(),
                                View::Invoices => {}
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                if self.view == View::Invoices {
                    let r = ui.add(
                        TextEdit::singleline(&mut self.search)
                            .hint_text("Find by number, client or job")
                            .desired_width(f32::INFINITY),
                    );
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.filter, Filter::All, "All");
                        ui.selectable_value(&mut self.filter, Filter::Unpaid, "Unpaid");
                        ui.selectable_value(&mut self.filter, Filter::Paid, "Paid");
                    });
                    ui.add_space(6.0);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.view {
                        View::Jobs => self.job_list(ui),
                        View::Invoices => self.invoice_list(ui),
                        View::Clients => self.client_list(ui),
                        View::You => self.identity_list(ui),
                    });
            });
    }

    fn job_list(&mut self, ui: &mut egui::Ui) {
        let t = today();
        if self.data.jobs.is_empty() {
            empty_note(ui, "No jobs yet.");
            return;
        }
        let mut order: Vec<usize> = (0..self.data.jobs.len()).collect();
        order.sort_by_key(|&i| (self.data.jobs[i].archived, !self.data.jobs[i].is_ready(t)));
        let mut shown_archived = false;
        for i in order {
            let j = &self.data.jobs[i];
            if j.archived && !shown_archived {
                shown_archived = true;
                ui.add_space(10.0);
                ui.label(RichText::new("Archived").small().weak());
            }
            let client = self
                .data
                .client(j.client)
                .map(|c| c.label())
                .unwrap_or("No client");
            let sym = self
                .data
                .identity(j.identity)
                .map(|i| i.currency.as_str())
                .unwrap_or("$");
            let total = model::totals(&j.lines, j.tax, j.tax_rate).total;
            let (second, color) = if j.is_ready(t) {
                ("Ready to invoice".to_string(), Some(green(ui)))
            } else if let (true, Some(d)) = (j.repeat != Repeat::Never, j.next_date) {
                (format!("{client} · next {}", short_date(d, t)), None)
            } else {
                (client.to_string(), None)
            };
            let r = list_row(
                ui,
                self.sel_job == Some(j.id),
                j.label(),
                &second,
                color,
                &format_money(sym, total),
                None,
            );
            if r.clicked() {
                self.sel_job = Some(j.id);
            }
        }
    }

    fn invoice_list(&mut self, ui: &mut egui::Ui) {
        let t = today();
        let q = self.search.trim().to_lowercase();
        let mut shown = 0;
        for inv in self.data.invoices.iter().rev() {
            let keep = match self.filter {
                Filter::All => true,
                Filter::Unpaid => inv.status == Status::Unpaid,
                Filter::Paid => matches!(inv.status, Status::Paid(_)),
            };
            let hay = format!(
                "{} {} {} {}",
                inv.number,
                inv.to.label(),
                inv.job_name,
                inv.from.label()
            )
            .to_lowercase();
            if !keep || (!q.is_empty() && !hay.contains(&q)) {
                continue;
            }
            shown += 1;
            let (status, color) = status_text(ui, inv, t);
            let r = list_row(
                ui,
                self.sel_invoice == Some(inv.id),
                &format!("{}  {}", inv.number, inv.to.label()),
                &format!("{} · {}", short_date(inv.issued, t), status),
                color,
                &inv.from.money(inv.totals().total),
                (inv.status == Status::Void).then(|| ui.visuals().weak_text_color()),
            );
            if r.clicked() {
                self.sel_invoice = Some(inv.id);
            }
        }
        if shown == 0 {
            empty_note(
                ui,
                if self.data.invoices.is_empty() {
                    "Invoices you make show up here."
                } else {
                    "Nothing matches."
                },
            );
        }
    }

    fn client_list(&mut self, ui: &mut egui::Ui) {
        if self.data.clients.is_empty() {
            empty_note(ui, "No clients yet.");
        }
        let mut order: Vec<usize> = (0..self.data.clients.len()).collect();
        order.sort_by_key(|&i| self.data.clients[i].label().to_lowercase());
        for i in order {
            let c = &self.data.clients[i];
            let first = c.address.lines().next().unwrap_or("").trim().to_string();
            let count = self
                .data
                .invoices
                .iter()
                .filter(|v| v.to.id == c.id)
                .count();
            let second = match (first.is_empty(), count) {
                (true, 0) => String::new(),
                (true, n) => plural(n, "invoice"),
                (false, 0) => first,
                (false, n) => format!("{first} · {}", plural(n, "invoice")),
            };
            if list_row(
                ui,
                self.sel_client == Some(c.id),
                c.label(),
                &second,
                None,
                "",
                None,
            )
            .clicked()
            {
                self.sel_client = Some(c.id);
            }
        }
    }

    fn identity_list(&mut self, ui: &mut egui::Ui) {
        for i in &self.data.identities {
            let second = if i.business.trim().is_empty() {
                String::new()
            } else {
                i.name.clone()
            };
            if list_row(
                ui,
                self.sel_identity == Some(i.id),
                i.label(),
                &second,
                None,
                "",
                None,
            )
            .clicked()
            {
                self.sel_identity = Some(i.id);
            }
        }
        if self.data.identities.is_empty() {
            empty_note(ui, "Add your details to start.");
        }
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        let pages = match self.view {
            View::Jobs => self.selected_job().and_then(|j| {
                self.data.identity(j.identity)?;
                let t = today();
                let due = self
                    .data
                    .identity(j.identity)
                    .map(|i| i.due_days)
                    .unwrap_or(14);
                let asked = vec![t; j.lines.len()];
                let inv = model::draft_invoice(
                    &self.data,
                    j,
                    self.next_number(j.identity),
                    t,
                    t + Days::new(due as u64),
                    &asked,
                );
                Some(layout::layout(&inv))
            }),
            View::Invoices => self.selected_invoice().map(layout::layout),
            _ => None,
        };
        let Some(pages) = pages else { return };
        let bg = if ui.visuals().dark_mode {
            Color32::from_gray(22)
        } else {
            Color32::from_rgb(232, 232, 228)
        };
        egui::Panel::right("preview")
            .resizable(true)
            .default_size(340.0)
            .size_range(260.0..=900.0)
            .frame(egui::Frame::NONE.fill(bg))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| preview::pages(ui, &pages));
            });
    }

    // ---------------------------------------------------------- detail

    fn detail(&mut self, ui: &mut egui::Ui) {
        match self.view {
            View::Jobs => self.job_detail(ui),
            View::Invoices => self.invoice_detail(ui),
            View::Clients => self.client_detail(ui),
            View::You => self.identity_detail(ui),
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.add_space(30.0);
        ui.label(heading("Start with your details", 22.0));
        ui.add_space(6.0);
        ui.label("They go at the top of every invoice: name, address and where to pay you.");
        ui.label(RichText::new("Everything stays on this computer.").weak());
        ui.add_space(14.0);
        if ui
            .button(RichText::new("Add your details").strong())
            .clicked()
        {
            self.new_identity();
        }
    }

    fn job_detail(&mut self, ui: &mut egui::Ui) {
        if self.data.identities.is_empty() {
            return self.welcome(ui);
        }
        let Some(idx) = self
            .sel_job
            .and_then(|id| self.data.jobs.iter().position(|j| j.id == id))
        else {
            ui.add_space(30.0);
            ui.label(heading("Jobs", 22.0));
            ui.add_space(6.0);
            ui.label("A job is something you bill for, like cleaning or rent. It holds the charges and who they're for. Make an invoice from it whenever you need one, or have it repeat.");
            ui.add_space(14.0);
            if ui.button(RichText::new("New job").strong()).clicked() {
                self.new_job();
            }
            return;
        };
        let t = today();
        let identities: Vec<(u64, String)> = self
            .data
            .identities
            .iter()
            .map(|i| (i.id, i.label().to_string()))
            .collect();
        let clients: Vec<(u64, String)> = self
            .data
            .clients
            .iter()
            .map(|c| (c.id, c.label().to_string()))
            .collect();
        let mut make = false;
        let mut add_client = false;
        let job_id = self.data.jobs[idx].id;
        let sym = {
            let j = &self.data.jobs[idx];
            self.data
                .identity(j.identity)
                .map(|i| i.currency.clone())
                .unwrap_or_else(|| "$".into())
        };
        let tax_label = {
            let j = &self.data.jobs[idx];
            self.data
                .identity(j.identity)
                .map(|i| i.tax_label.clone())
                .unwrap_or_else(|| "Tax".into())
        };
        let has_from = {
            let j = &self.data.jobs[idx];
            self.data.identity(j.identity).is_some()
        };
        let made: Vec<(u64, String, NaiveDate, i64, Status)> = self
            .data
            .invoices
            .iter()
            .filter(|i| i.job == Some(job_id))
            .map(|i| (i.id, i.number.clone(), i.issued, i.totals().total, i.status))
            .collect();
        let mut open_invoice = None;

        let job = &mut self.data.jobs[idx];
        ui.add(
            TextEdit::singleline(&mut job.name)
                .hint_text("Job name")
                .font(FontId::new(22.0, FontFamily::Name(SEMIBOLD.into())))
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let b = egui::Button::new(
                RichText::new("Make invoice…")
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(ACCENT);
            if ui
                .add_enabled(has_from, b)
                .on_hover_text(shortcut_hint("Return"))
                .on_disabled_hover_text("Pick who it's from first.")
                .clicked()
            {
                make = true;
            }
            if job.is_ready(t) {
                ui.label(RichText::new("Ready to invoice").color(green(ui)));
            } else if let (true, Some(d)) = (job.repeat != Repeat::Never, job.next_date) {
                ui.label(muted(&format!("Next one {}", short_date(d, t))));
            }
        });
        ui.add_space(10.0);

        egui::Grid::new("job-who")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label(muted("From"));
                pick(
                    ui,
                    "job-from",
                    &mut job.identity,
                    &identities,
                    "Pick who it's from",
                );
                ui.end_row();
                ui.label(muted("To"));
                ui.horizontal(|ui| {
                    pick(ui, "job-to", &mut job.client, &clients, "Pick a client");
                    if ui.button("New client").clicked() {
                        add_client = true;
                    }
                });
                ui.end_row();
            });

        section(ui, "Charges");
        lines_editor(ui, ("job", job_id), &mut job.lines, &sym, true);
        ui.add_space(6.0);
        ui.label(
            RichText::new("Tip: {month}, {last month} and {year} in a description fill in when the invoice is made.")
                .small()
                .weak(),
        );

        section(ui, "Tax");
        tax_editor(ui, &mut job.tax, &mut job.tax_rate, &tax_label);
        ui.add_space(8.0);
        totals_block(ui, &job.lines, job.tax, job.tax_rate, &sym, &tax_label);

        section(ui, "Notes");
        ui.add(
            TextEdit::multiline(&mut job.notes)
                .hint_text("Printed under the charges")
                .desired_rows(2)
                .desired_width(ui.available_width()),
        );

        section(ui, "Repeat");
        ui.horizontal(|ui| {
            let before = job.repeat;
            egui::ComboBox::from_id_salt("repeat")
                .selected_text(job.repeat.label())
                .show_ui(ui, |ui| {
                    for r in Repeat::ALL {
                        ui.selectable_value(&mut job.repeat, r, r.label());
                    }
                });
            if before == Repeat::Never && job.repeat != Repeat::Never && job.next_date.is_none() {
                job.next_date = Some(t);
            }
            if job.repeat != Repeat::Never {
                ui.label(muted("next on"));
                let mut d = job.next_date.unwrap_or(t);
                date_button(ui, "next-date", &mut d);
                job.next_date = Some(d);
            }
        });
        if job.repeat != Repeat::Never {
            ui.checkbox(
                &mut job.auto_make,
                "Make it for me when I open Chit on or after that day",
            );
            ui.label(
                RichText::new(
                    "Otherwise the job shows as ready and waits for you. Dates asked for use the invoice date.",
                )
                .small()
                .weak(),
            );
        }

        ui.add_space(10.0);
        ui.checkbox(&mut job.archived, "Archived");

        if !made.is_empty() {
            section(ui, "Made from this job");
            for (id, number, issued, total, status) in made.iter().rev().take(12) {
                ui.horizontal(|ui| {
                    if ui.link(number).clicked() {
                        open_invoice = Some(*id);
                    }
                    ui.label(muted(&short_date(*issued, t)));
                    ui.label(format_money(&sym, *total));
                    if let Status::Paid(_) = status {
                        ui.label(RichText::new("paid").color(green(ui)));
                    }
                });
            }
        }

        if add_client {
            let id = self.new_client();
            if let Some(j) = self.data.jobs.iter_mut().find(|j| j.id == job_id) {
                j.client = id;
            }
            self.view = View::Clients;
        }
        if make {
            self.open_make(job_id);
        }
        if let Some(id) = open_invoice {
            self.sel_invoice = Some(id);
            self.view = View::Invoices;
        }
    }

    fn invoice_detail(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self
            .sel_invoice
            .and_then(|id| self.data.invoices.iter().position(|i| i.id == id))
        else {
            ui.add_space(30.0);
            ui.label(heading("Invoices", 22.0));
            ui.add_space(6.0);
            ui.label("Every invoice you make is kept here with its PDF. Mark them paid as the money comes in.");
            return;
        };
        let t = today();
        let ctx = ui.ctx().clone();
        let id = self.data.invoices[idx].id;
        let (status_label, status_color) = status_text(ui, &self.data.invoices[idx], t);
        let pdf_exists = {
            let p = &self.data.invoices[idx].pdf;
            !p.is_empty() && Path::new(p).exists()
        };
        let mut action: Option<Cmd> = None;
        let mut paid_date: Option<NaiveDate> = None;

        let inv = &mut self.data.invoices[idx];
        let before = inv.clone();
        ui.horizontal(|ui| {
            ui.label(heading(&format!("Invoice {}", inv.number), 22.0));
            ui.add_space(8.0);
            ui.label(
                RichText::new(&status_label)
                    .color(status_color.unwrap_or(ui.visuals().weak_text_color())),
            );
        });
        ui.label(muted(&format!(
            "{} to {}",
            inv.from.label(),
            inv.to.label()
        )));
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            match inv.status {
                Status::Unpaid => {
                    if ui.button(RichText::new("Mark as paid").strong()).clicked() {
                        action = Some(Cmd::MarkPaid);
                    }
                }
                Status::Paid(mut d) => {
                    ui.label(muted("Paid on"));
                    if date_button(ui, "paid-on", &mut d).changed() {
                        paid_date = Some(d);
                    }
                    if ui.button("Mark as unpaid").clicked() {
                        action = Some(Cmd::MarkUnpaid);
                    }
                }
                Status::Void => {
                    if ui.button("Mark as unpaid").clicked() {
                        action = Some(Cmd::MarkUnpaid);
                    }
                }
            }
            if ui
                .add_enabled(pdf_exists, egui::Button::new("Open PDF"))
                .clicked()
            {
                action = Some(Cmd::OpenPdf);
            }
            if ui
                .add_enabled(pdf_exists, egui::Button::new(menu::REVEAL_LABEL))
                .clicked()
            {
                action = Some(Cmd::RevealPdf);
            }
        });
        if !inv.pdf.is_empty() && !pdf_exists {
            ui.add_space(4.0);
            ui.label(
                RichText::new("The PDF isn't where it was saved. Save it again to make a new one.")
                    .color(AMBER),
            );
        }
        if inv.stale {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("The PDF doesn't have these changes yet.").color(AMBER));
                if ui.button("Save PDF again").clicked() {
                    action = Some(Cmd::SavePdf);
                }
            });
        }

        section(ui, "Dates");
        egui::Grid::new("inv-dates")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label(muted("Number"));
                ui.add(TextEdit::singleline(&mut inv.number).desired_width(120.0));
                ui.end_row();
                ui.label(muted("Date"));
                date_button(ui, "inv-issued", &mut inv.issued);
                ui.end_row();
                ui.label(muted("Due"));
                date_button(ui, "inv-due", &mut inv.due);
                ui.end_row();
            });

        let sym = inv.from.currency.clone();
        let tax_label = inv.from.tax_label.clone();
        section(ui, "Charges");
        lines_editor(ui, ("inv", id), &mut inv.lines, &sym, false);
        section(ui, "Tax");
        tax_editor(ui, &mut inv.tax, &mut inv.tax_rate, &tax_label);
        ui.add_space(8.0);
        totals_block(ui, &inv.lines, inv.tax, inv.tax_rate, &sym, &tax_label);
        section(ui, "Notes");
        ui.add(
            TextEdit::multiline(&mut inv.notes)
                .desired_rows(2)
                .desired_width(ui.available_width()),
        );
        ui.add_space(14.0);
        ui.label(
            RichText::new(
                "This invoice keeps its own copy of your details and the client's, so editing those later doesn't change it.",
            )
            .small()
            .weak(),
        );
        if !inv.pdf.is_empty() {
            ui.label(RichText::new(&inv.pdf).small().weak());
        }

        let mut after = inv.clone();
        after.stale = before.stale;
        if after != before {
            inv.stale = true;
        }
        if let Some(d) = paid_date {
            self.set_status(&ctx, id, Status::Paid(d));
        }
        if let Some(c) = action {
            self.run(&ctx, c);
        }
    }

    fn client_detail(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self
            .sel_client
            .and_then(|id| self.data.clients.iter().position(|c| c.id == id))
        else {
            ui.add_space(30.0);
            ui.label(heading("Clients", 22.0));
            ui.add_space(6.0);
            ui.label(
                "The people and companies you bill. Their name and address go under \"Bill to\".",
            );
            ui.add_space(14.0);
            if ui.button(RichText::new("New client").strong()).clicked() {
                self.new_client();
            }
            return;
        };
        let t = today();
        let cid = self.data.clients[idx].id;
        let invoices: Vec<(u64, String, NaiveDate, String, Status)> = self
            .data
            .invoices
            .iter()
            .filter(|i| i.to.id == cid)
            .map(|i| {
                (
                    i.id,
                    i.number.clone(),
                    i.issued,
                    i.from.money(i.totals().total),
                    i.status,
                )
            })
            .collect();
        let c = &mut self.data.clients[idx];
        ui.add(
            TextEdit::singleline(&mut c.name)
                .hint_text("Client name")
                .font(FontId::new(22.0, FontFamily::Name(SEMIBOLD.into())))
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        form(ui, "client-form", |ui| {
            field_multi(ui, "Address", &mut c.address, "Street, town, postcode");
            field(ui, "Email", &mut c.email, "");
            field(
                ui,
                "Reference",
                &mut c.reference,
                "Their order or account number",
            );
        });
        if !invoices.is_empty() {
            section(ui, "Invoices");
            let mut open = None;
            for (id, number, issued, total, status) in invoices.iter().rev() {
                ui.horizontal(|ui| {
                    if ui.link(number).clicked() {
                        open = Some(*id);
                    }
                    ui.label(muted(&short_date(*issued, t)));
                    ui.label(total);
                    if let Status::Paid(_) = status {
                        ui.label(RichText::new("paid").color(green(ui)));
                    }
                });
            }
            if let Some(id) = open {
                self.sel_invoice = Some(id);
                self.view = View::Invoices;
            }
        }
    }

    fn identity_detail(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self
            .sel_identity
            .and_then(|id| self.data.identities.iter().position(|i| i.id == id))
        else {
            if self.data.identities.is_empty() {
                return self.welcome(ui);
            }
            ui.add_space(30.0);
            ui.label("Pick an identity on the left.");
            return;
        };
        let dir = self.dir.clone();
        let i = &mut self.data.identities[idx];
        ui.label(heading("Your details", 22.0));
        ui.label(muted("Shown at the top of each invoice. Invoices already made keep the details they were made with."));
        ui.add_space(6.0);

        section(ui, "Name and contact");
        form(ui, "id-contact", |ui| {
            field(ui, "Name", &mut i.name, "Your full name");
            field(ui, "Business", &mut i.business, "Optional trading name");
            field_multi(ui, "Address", &mut i.address, "Street, town, postcode");
            field(ui, "Phone", &mut i.phone, "");
            field(ui, "Email", &mut i.email, "");
        });

        section(ui, "Getting paid");
        form(ui, "id-pay", |ui| {
            field(ui, "Bank", &mut i.bank_name, "Bank name");
            field(ui, "Account", &mut i.bank_account, "Account number");
            ui.label(muted("Pay within"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut i.due_days).range(0..=365));
                ui.label("days");
            });
            ui.end_row();
            field_multi(
                ui,
                "Footer",
                &mut i.footer,
                "Anything else to print at the bottom",
            );
        });

        section(ui, "Money and tax");
        form(ui, "id-money", |ui| {
            ui.label(muted("Currency"));
            ui.add(TextEdit::singleline(&mut i.currency).desired_width(60.0));
            ui.end_row();
            ui.label(muted("Tax name"));
            ui.add(
                TextEdit::singleline(&mut i.tax_label)
                    .hint_text("GST, VAT")
                    .desired_width(100.0),
            );
            ui.end_row();
            field(ui, "Tax number", &mut i.tax_id, "Printed when filled in");
        });

        section(ui, "Invoice numbers and dates");
        form(ui, "id-numbers", |ui| {
            ui.label(muted("Next number"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut i.next_number).range(1..=999_999_999));
                ui.label(muted(&format!(
                    "shows as {}",
                    i.format_number(i.next_number)
                )));
            });
            ui.end_row();
            ui.label(muted("Prefix"));
            ui.add(
                TextEdit::singleline(&mut i.number_prefix)
                    .hint_text("e.g. INV-")
                    .desired_width(100.0),
            );
            ui.end_row();
            ui.label(muted("Digits"));
            ui.add(egui::DragValue::new(&mut i.number_digits).range(1..=9));
            ui.end_row();
            ui.label(muted("Date style"));
            let example = NaiveDate::from_ymd_opt(2026, 11, 8).unwrap();
            egui::ComboBox::from_id_salt("date-style")
                .selected_text(i.date_style.format(example))
                .show_ui(ui, |ui| {
                    for s in DateStyle::ALL {
                        ui.selectable_value(&mut i.date_style, s, s.format(example));
                    }
                });
            ui.end_row();
        });

        section(ui, "Saving PDFs");
        form(ui, "id-files", |ui| {
            ui.label(muted("Folder"));
            ui.horizontal(|ui| {
                let shown = store::pdf_dir(&dir, &i.folder);
                ui.label(RichText::new(shown.to_string_lossy()).small());
                if ui.button("Change…").clicked()
                    && let Some(p) = rfd::FileDialog::new().set_directory(&shown).pick_folder()
                {
                    i.folder = p.to_string_lossy().into_owned();
                }
                if !i.folder.is_empty() && ui.button("Reset").clicked() {
                    i.folder.clear();
                }
            });
            ui.end_row();
            ui.label(muted("File name"));
            ui.add(TextEdit::singleline(&mut i.file_name).desired_width(320.0));
            ui.end_row();
            ui.label("");
            let sample = Invoice {
                number: i.format_number(i.next_number),
                job_name: "Window cleaning".into(),
                issued: today(),
                to: Client {
                    name: "Client name".into(),
                    ..Default::default()
                },
                ..Default::default()
            };
            ui.label(
                RichText::new(format!(
                    "{}.pdf\nUse {{number}}, {{job}}, {{client}}, {{date}}, {{dd}}, {{mm}}, {{yy}} and {{yyyy}}.",
                    model::file_name(&i.file_name, &sample)
                ))
                .small()
                .weak(),
            );
            ui.end_row();
        });
    }

    // ------------------------------------------------------------ windows

    fn make_window(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.make.take() else {
            return;
        };
        let Some(job) = self.data.jobs.iter().find(|j| j.id == m.job).cloned() else {
            return;
        };
        let style = self
            .data
            .identity(job.identity)
            .map(|i| i.date_style)
            .unwrap_or_default();
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("make")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(heading(&format!("Make invoice: {}", job.label()), 18.0));
            ui.add_space(10.0);
            egui::Grid::new("make-grid")
                .num_columns(2)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    ui.label(muted("Number"));
                    ui.add(TextEdit::singleline(&mut m.number).desired_width(120.0));
                    ui.end_row();
                    ui.label(muted("Date"));
                    let before = m.issued;
                    date_button(ui, "make-issued", &mut m.issued);
                    if m.issued != before {
                        m.due += m.issued - before;
                    }
                    ui.end_row();
                    ui.label(muted("Due"));
                    date_button(ui, "make-due", &mut m.due);
                    ui.end_row();
                    let mut k = 0;
                    for l in job.lines.iter() {
                        if l.date == LineDate::Ask {
                            let name = if l.description.trim().is_empty() {
                                "Charge date".to_string()
                            } else {
                                truncate(&model::fill_tokens(&l.description, m.issued), 28)
                            };
                            ui.label(muted(&name));
                            if let Some(d) = m.asked.get_mut(k) {
                                date_button(ui, &format!("make-ask-{k}"), d);
                            }
                            ui.end_row();
                            k += 1;
                        }
                    }
                });
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Dated {}", style.format(m.issued)))
                    .small()
                    .weak(),
            );
            ui.checkbox(&mut m.open_after, "Open the PDF when it's made");
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = egui::Button::new(RichText::new("Make invoice").strong()).fill(ACCENT);
                if ui.add(b).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command)
                {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() {
            open = false;
        }
        if go {
            let asked = m.asked.clone();
            match self.make_invoice(m.job, m.number.clone(), m.issued, m.due, &asked) {
                Ok((id, path)) => {
                    self.save_now();
                    if m.open_after {
                        open_path(&path.to_string_lossy());
                    }
                    let number = m.number.clone();
                    self.toast = Some(Toast {
                        text: format!("Made invoice {number}."),
                        undo: None,
                        open: Some(path),
                        until: ctx.input(|i| i.time) + 6.0,
                    });
                    self.sel_invoice = Some(id);
                }
                Err(e) => {
                    self.save_error = Some(e);
                }
            }
            return;
        }
        if open && !cancel {
            self.make = Some(m);
        }
    }

    fn toast_area(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let now = ctx.input(|i| i.time);
        if now > t.until {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(t.until - now));
        let mut undo = false;
        let mut close = false;
        let mut open: Option<PathBuf> = None;
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(&t.text);
                            if let Some(p) = &t.open
                                && ui.button("Open PDF").clicked()
                            {
                                open = Some(p.clone());
                            }
                            if t.undo.is_some() && ui.button("Undo").clicked() {
                                undo = true;
                            }
                            if ui.small_button("×").clicked() {
                                close = true;
                            }
                        });
                    });
            });
        if let Some(p) = open {
            open_path(&p.to_string_lossy());
            close = true;
        }
        if undo {
            if let Some(d) = self.toast.take().and_then(|t| t.undo) {
                self.data = d;
            }
        } else if close {
            self.toast = None;
        }
    }

    fn notes_window(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.show_notes.clone() else {
            return;
        };
        let mut open = true;
        egui::Window::new(format!("What's new in {}", rel.version))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(420.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        ui.label(if rel.notes.is_empty() {
                            "No notes for this release."
                        } else {
                            &rel.notes
                        });
                    });
                ui.add_space(6.0);
                ui.hyperlink_to("Release page", &rel.page);
            });
        if !open {
            self.show_notes = None;
        }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        egui::Window::new("About Chit")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(heading("Chit", 20.0));
                ui.label(format!("Version {}", update::current_version()));
                ui.label("Simple, free, local invoices.");
                ui.add_space(6.0);
                ui.hyperlink_to("github.com/Antoinenz/chit", REPO_URL);
                ui.label(
                    RichText::new("© 2026 Antoine Rossi. MIT licence.")
                        .small()
                        .weak(),
                );
            });
        if !open {
            self.show_about = false;
        }
    }
}

// ============================================================ shared bits

fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.spacing.interact_size.y = 26.0;
        s.visuals.selection.bg_fill = ACCENT;
        s.visuals.hyperlink_color = if s.visuals.dark_mode {
            Color32::from_rgb(110, 190, 140)
        } else {
            ACCENT
        };
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.open,
            &mut s.visuals.widgets.noninteractive,
        ] {
            w.corner_radius = 6.into();
        }
        s.visuals.window_corner_radius = 10.into();
        s.visuals.menu_corner_radius = 8.into();
        s.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(20.0, FontFamily::Name(SEMIBOLD.into())),
        );
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.0));
    });
}

fn heading(text: &str, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name(SEMIBOLD.into())))
}

fn muted(text: &str) -> RichText {
    RichText::new(text).weak()
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(18.0);
    ui.label(heading(title, 14.0));
    ui.add_space(4.0);
}

fn stat(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(RichText::new(value).font(FontId::new(15.0, FontFamily::Name(SEMIBOLD.into()))));
    ui.label(RichText::new(label).small().weak());
}

fn empty_note(ui: &mut egui::Ui, text: &str) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(muted(text));
    });
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

fn shortcut_hint(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘ {key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// "17 Nov", or "17 Nov 2025" when not this year.
fn short_date(d: NaiveDate, today: NaiveDate) -> String {
    if d.year() == today.year() {
        d.format("%-d %b").to_string()
    } else {
        d.format("%-d %b %Y").to_string()
    }
}

fn status_text(ui: &egui::Ui, inv: &Invoice, t: NaiveDate) -> (String, Option<Color32>) {
    match inv.status {
        Status::Void => ("void".into(), None),
        Status::Paid(d) => (format!("paid {}", short_date(d, t)), Some(green(ui))),
        Status::Unpaid => {
            let days = (inv.due - t).num_days();
            match days {
                0 => ("due today".into(), Some(AMBER)),
                1 => ("due tomorrow".into(), None),
                d if d > 1 => (format!("due in {d} days"), None),
                -1 => ("1 day late".into(), Some(RED)),
                d => (format!("{} days late", -d), Some(RED)),
            }
        }
    }
}

/// A two-line row for the middle list.
fn list_row(
    ui: &mut egui::Ui,
    selected: bool,
    title: &str,
    second: &str,
    second_color: Option<Color32>,
    right: &str,
    title_color: Option<Color32>,
) -> egui::Response {
    let h = if second.is_empty() { 34.0 } else { 48.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let v = ui.visuals();
    if selected {
        ui.painter()
            .rect_filled(rect, 6.0, v.selection.bg_fill.gamma_multiply(0.3));
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 6.0, v.widgets.hovered.weak_bg_fill);
    }
    let text = title_color.unwrap_or(v.strong_text_color());
    let weak = v.weak_text_color();
    let pad = 10.0;
    let right_w = if right.is_empty() {
        0.0
    } else {
        let g = ui.painter().layout_no_wrap(
            right.to_string(),
            FontId::proportional(13.0),
            v.text_color(),
        );
        let w = g.size().x;
        let pos = egui::pos2(rect.right() - pad - w, rect.top() + 8.0);
        ui.painter().galley(pos, g, v.text_color());
        w + 10.0
    };
    let max = rect.width() - pad * 2.0 - right_w;
    let clip = |s: &str, font: &FontId| -> std::sync::Arc<egui::Galley> {
        let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), font.clone(), text);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max);
        ui.painter().layout_job(job)
    };
    let title_g = clip(title, &FontId::proportional(14.0));
    ui.painter().galley_with_override_text_color(
        egui::pos2(rect.left() + pad, rect.top() + 7.0),
        title_g,
        text,
    );
    if !second.is_empty() {
        let g = clip(second, &FontId::proportional(12.0));
        ui.painter().galley_with_override_text_color(
            egui::pos2(rect.left() + pad, rect.top() + 26.0),
            g,
            second_color.unwrap_or(weak),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn pick(ui: &mut egui::Ui, salt: &str, value: &mut u64, options: &[(u64, String)], empty: &str) {
    let current = options
        .iter()
        .find(|(id, _)| id == value)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| empty.to_string());
    egui::ComboBox::from_id_salt(salt)
        .selected_text(current)
        .width(240.0)
        .show_ui(ui, |ui| {
            for (id, label) in options {
                ui.selectable_value(value, *id, label);
            }
        });
}

fn form(ui: &mut egui::Ui, salt: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(salt)
        .num_columns(2)
        .spacing([14.0, 8.0])
        .min_col_width(96.0)
        .show(ui, add);
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(muted(label));
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(320.0),
    );
    ui.end_row();
}

fn field_multi(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(muted(label));
    ui.add(
        TextEdit::multiline(value)
            .hint_text(hint)
            .desired_rows(3)
            .desired_width(320.0),
    );
    ui.end_row();
}

/// A number box that keeps what you type while it has focus and shows the
/// formatted value otherwise.
fn num_edit(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: f64,
    width: f32,
    fmt: impl Fn(f64) -> String,
    parse: impl Fn(&str) -> Option<f64>,
) -> Option<f64> {
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| fmt(value));
    let r = ui.add(
        TextEdit::singleline(&mut text)
            .id(id.with("edit"))
            .desired_width(width)
            .align(egui::Align2::RIGHT_CENTER),
    );
    let mut out = None;
    if r.changed()
        && let Some(v) = parse(&text)
        && v != value
    {
        out = Some(v);
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    out
}

/// egui's date picker works on jiff dates; Chit stores chrono dates.
fn date_button(ui: &mut egui::Ui, salt: &str, d: &mut NaiveDate) -> egui::Response {
    let mut j =
        jiff::civil::Date::new(d.year() as i16, d.month() as i8, d.day() as i8).unwrap_or_default();
    let r = ui.add(
        egui_extras::DatePickerButton::new(&mut j)
            .id_salt(salt)
            .show_icon(false)
            .calendar_week(false)
            .format("%-d %b %Y"),
    );
    if let Some(n) = NaiveDate::from_ymd_opt(j.year() as i32, j.month() as u32, j.day() as u32)
        && n != *d
    {
        *d = n;
    }
    r
}

fn date_label(d: LineDate) -> &'static str {
    match d {
        LineDate::None => "No date",
        LineDate::Invoice => "Invoice date",
        LineDate::Ask => "Ask each time",
        LineDate::Fixed(_) => "On a date",
    }
}

fn lines_editor(ui: &mut egui::Ui, salt: (&str, u64), lines: &mut Vec<Line>, sym: &str, job: bool) {
    let mut remove = None;
    let mut move_up = None;
    let base = egui::Id::unique(salt);
    let rule = ui.visuals().widgets.noninteractive.bg_stroke;
    for (i, l) in lines.iter_mut().enumerate() {
        let id = base.with(i);
        if i > 0 {
            ui.add_space(4.0);
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top(), rule);
            ui.add_space(8.0);
        }
        // Line one: what it's for, and the row's own buttons.
        ui.horizontal(|ui| {
            let buttons = if i > 0 { 70.0 } else { 40.0 };
            ui.add(
                TextEdit::singleline(&mut l.description)
                    .id(id.with("desc"))
                    .hint_text("What it's for")
                    .desired_width((ui.available_width() - buttons).max(120.0)),
            );
            if i > 0 && ui.small_button("↑").on_hover_text("Move up").clicked() {
                move_up = Some(i);
            }
            if ui.small_button("×").on_hover_text("Remove").clicked() {
                remove = Some(i);
            }
        });
        // Line two: date, quantity times price, and the amount.
        ui.horizontal_wrapped(|ui| {
            if let LineDate::Fixed(mut d) = l.date {
                if date_button(ui, &format!("{id:?}-d"), &mut d).changed() {
                    l.date = LineDate::Fixed(d);
                }
                if ui.small_button("×").on_hover_text("No date").clicked() {
                    l.date = LineDate::None;
                }
            } else {
                let mut kind = match l.date {
                    LineDate::None => 0,
                    LineDate::Invoice => 1,
                    LineDate::Ask => 2,
                    LineDate::Fixed(_) => 3,
                };
                let before = kind;
                egui::ComboBox::from_id_salt(id.with("k"))
                    .selected_text(date_label(l.date))
                    .width(118.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut kind, 0, "No date");
                        if job {
                            ui.selectable_value(&mut kind, 1, "Invoice date");
                            ui.selectable_value(&mut kind, 2, "Ask each time");
                        }
                        ui.selectable_value(&mut kind, 3, "On a date");
                    });
                if kind != before {
                    l.date = match kind {
                        0 => LineDate::None,
                        1 => LineDate::Invoice,
                        2 => LineDate::Ask,
                        _ => LineDate::Fixed(today()),
                    };
                }
            }
            ui.add_space(10.0);
            if let Some(q) = num_edit(ui, id.with("q"), l.qty, 40.0, model::format_qty, |s| {
                s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
            }) {
                l.qty = q;
            }
            ui.label(muted(&format!("× {sym}")));
            if let Some(c) = num_edit(
                ui,
                id.with("p"),
                l.unit as f64,
                76.0,
                |v| format_money("", v as i64),
                |s| model::parse_money(s).map(|c| c as f64),
            ) {
                l.unit = c as i64;
            }
            ui.label(muted("="));
            ui.label(RichText::new(format_money(sym, l.amount())).strong());
        });
    }
    if let Some(i) = remove {
        lines.remove(i);
    }
    if let Some(i) = move_up {
        lines.swap(i, i - 1);
    }
    ui.add_space(8.0);
    if ui.button("Add charge").clicked() {
        let date = lines.last().map(|l| l.date).unwrap_or_default();
        lines.push(Line {
            date,
            ..Default::default()
        });
    }
}

fn tax_editor(ui: &mut egui::Ui, mode: &mut TaxMode, rate: &mut f64, label: &str) {
    ui.horizontal(|ui| {
        let label = if label.trim().is_empty() {
            "tax"
        } else {
            label
        };
        ui.radio_value(mode, TaxMode::None, "None");
        ui.radio_value(mode, TaxMode::Added, format!("Add {label}"));
        ui.radio_value(mode, TaxMode::Included, format!("Prices include {label}"));
        if *mode != TaxMode::None {
            ui.add(
                egui::DragValue::new(rate)
                    .range(0.0..=100.0)
                    .speed(0.1)
                    .suffix("%"),
            );
        }
    });
}

fn totals_block(
    ui: &mut egui::Ui,
    lines: &[Line],
    mode: TaxMode,
    rate: f64,
    sym: &str,
    label: &str,
) {
    let t = model::totals(lines, mode, rate);
    let label = if label.trim().is_empty() {
        "Tax"
    } else {
        label
    };
    {
        {
            egui::Grid::new("totals")
                .num_columns(2)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    if mode == TaxMode::Added {
                        ui.label(muted("Subtotal"));
                        ui.label(format_money(sym, t.subtotal));
                        ui.end_row();
                        ui.label(muted(&format!("{label} {}", model::format_percent(rate))));
                        ui.label(format_money(sym, t.tax));
                        ui.end_row();
                    }
                    ui.label(heading("Total", 15.0));
                    ui.label(heading(&format_money(sym, t.total), 15.0));
                    ui.end_row();
                    if mode == TaxMode::Included {
                        ui.label(muted(&format!("includes {label}")));
                        ui.label(muted(&format_money(sym, t.tax)));
                        ui.end_row();
                    }
                });
        }
    }
}

// ------------------------------------------------------------- the system

pub fn open_path(target: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(target).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

fn reveal(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(dir) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}
