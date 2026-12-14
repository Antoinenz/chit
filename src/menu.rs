//! Menus. On macOS: the native menu bar (muda). On Windows and Linux: a menu
//! bar at the top of the window (egui), with Ctrl shortcuts.

use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_os = "macos", allow(dead_code))] // About comes from the native menu there
pub enum Cmd {
    NewJob,
    NewClient,
    NewIdentity,
    MakeInvoice,
    OpenPdf,
    RevealPdf,
    SavePdf,
    ExportCsv,
    ChooseDataFolder,
    ShowDataFolder,
    Close,
    ShowJobs,
    ShowInvoices,
    ShowClients,
    ShowYou,
    TogglePreview,
    Find,
    Delete,
    Duplicate,
    MarkPaid,
    MarkUnpaid,
    MarkVoid,
    About,
    Website,
    ReportProblem,
    CheckUpdates,
    ToggleAutoUpdate,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum View {
    #[default]
    Jobs,
    Invoices,
    Clients,
    You,
}

/// What the menus need to know to enable, tick and label their items.
#[derive(Clone, PartialEq, Default)]
pub struct MenuState {
    pub view: View,
    pub can_make: bool,
    pub has_pdf: bool,
    pub invoice: bool,
    pub paid: bool,
    pub void: bool,
    pub selected: bool,
    pub can_duplicate: bool,
    pub preview: bool,
    pub auto_update: bool,
    pub checking: bool,
}

pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show PDF in Finder"
} else if cfg!(windows) {
    "Show PDF in Explorer"
} else {
    "Show PDF in Folder"
};

// ------------------------------------------------------------------ macOS

#[cfg(target_os = "macos")]
pub use native::NativeMenu;

#[cfg(target_os = "macos")]
mod native {
    use super::{Cmd, MenuState, REVEAL_LABEL, View, egui};
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{
        AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem,
        Submenu,
    };
    use std::sync::mpsc::{Receiver, channel};

    #[derive(Clone, Copy)]
    enum Edit {
        Cut,
        Copy,
        Paste,
        SelectAll,
    }

    impl Edit {
        fn event(self) -> Option<egui::Event> {
            Some(match self {
                Edit::Cut => egui::Event::Cut,
                Edit::Copy => egui::Event::Copy,
                Edit::Paste => egui::Event::Paste(
                    arboard::Clipboard::new()
                        .and_then(|mut c| c.get_text())
                        .ok()
                        .filter(|t| !t.is_empty())?,
                ),
                Edit::SelectAll => egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
            })
        }
    }

    pub struct NativeMenu {
        _menu: Menu,
        ids: Vec<(MenuId, Cmd)>,
        edit: Vec<(MenuId, Edit)>,
        queued: Vec<MenuId>,
        rx: Receiver<MenuId>,
        state: Option<MenuState>,
        make: MenuItem,
        open_pdf: MenuItem,
        reveal: MenuItem,
        save_pdf: MenuItem,
        delete: MenuItem,
        duplicate: MenuItem,
        paid: MenuItem,
        unpaid: MenuItem,
        void: MenuItem,
        jobs: CheckMenuItem,
        invoices: CheckMenuItem,
        clients: CheckMenuItem,
        you: CheckMenuItem,
        preview: CheckMenuItem,
        check_updates: MenuItem,
        auto_update: CheckMenuItem,
    }

    fn acc(mods: Modifiers, code: Code) -> Option<Accelerator> {
        Some(Accelerator::new(mods, code))
    }

    impl NativeMenu {
        /// Builds the menu bar. Call once, on the main thread, after the app has launched.
        pub fn install(ctx: &egui::Context) -> Self {
            let cmd = Modifiers::META;
            let shift_cmd = Modifiers::META | Modifiers::SHIFT;

            let new_job = MenuItem::new("New Job", true, acc(cmd, Code::KeyN));
            let new_client = MenuItem::new("New Client", true, acc(shift_cmd, Code::KeyN));
            let new_identity = MenuItem::new("New Identity", true, None);
            let make = MenuItem::new("Make Invoice…", false, acc(cmd, Code::Enter));
            let open_pdf = MenuItem::new("Open PDF", false, acc(cmd, Code::KeyO));
            let reveal = MenuItem::new(REVEAL_LABEL, false, acc(shift_cmd, Code::KeyR));
            let save_pdf = MenuItem::new("Save PDF Again", false, acc(cmd, Code::KeyS));
            let export = MenuItem::new("Export Invoices as CSV…", true, None);
            let choose = MenuItem::new("Choose Data Folder…", true, None);
            let show_data = MenuItem::new("Show Data Folder", true, None);
            let close = MenuItem::new("Close Window", true, acc(cmd, Code::KeyW));
            let quit = MenuItem::new("Quit Chit", true, acc(cmd, Code::KeyQ));

            let cut = MenuItem::new("Cut", true, acc(cmd, Code::KeyX));
            let copy = MenuItem::new("Copy", true, acc(cmd, Code::KeyC));
            let paste = MenuItem::new("Paste", true, acc(cmd, Code::KeyV));
            let select_all = MenuItem::new("Select All", true, acc(cmd, Code::KeyA));
            let find = MenuItem::new("Find…", true, acc(cmd, Code::KeyF));
            let duplicate = MenuItem::new("Duplicate", false, acc(cmd, Code::KeyD));
            let delete = MenuItem::new("Delete…", false, acc(cmd, Code::Backspace));

            let jobs = CheckMenuItem::new("Jobs", true, true, acc(cmd, Code::Digit1));
            let invoices = CheckMenuItem::new("Invoices", true, false, acc(cmd, Code::Digit2));
            let clients = CheckMenuItem::new("Clients", true, false, acc(cmd, Code::Digit3));
            let you = CheckMenuItem::new("You", true, false, acc(cmd, Code::Digit4));
            let preview = CheckMenuItem::new("Show Preview", true, true, acc(cmd, Code::KeyP));

            let paid = MenuItem::new("Mark as Paid", false, acc(cmd, Code::KeyK));
            let unpaid = MenuItem::new("Mark as Unpaid", false, None);
            let void = MenuItem::new("Mark as Void", false, None);

            let website = MenuItem::new("Chit on GitHub", true, None);
            let report = MenuItem::new("Report a Problem", true, None);
            let check_updates = MenuItem::new("Check for Updates…", true, None);
            let auto_update =
                CheckMenuItem::new("Check for Updates Automatically", true, true, None);

            let about = PredefinedMenuItem::about(
                Some("About Chit"),
                Some(AboutMetadata {
                    name: Some("Chit".into()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    copyright: Some("© 2026 Antoine Rossi".into()),
                    ..Default::default()
                }),
            );
            let sep = PredefinedMenuItem::separator;

            let app_menu = Submenu::with_items(
                "Chit",
                true,
                &[
                    &about,
                    &check_updates,
                    &auto_update,
                    &sep(),
                    &PredefinedMenuItem::services(None),
                    &sep(),
                    &PredefinedMenuItem::hide(Some("Hide Chit")),
                    &PredefinedMenuItem::hide_others(None),
                    &PredefinedMenuItem::show_all(None),
                    &sep(),
                    &quit,
                ],
            )
            .unwrap();
            let file_menu = Submenu::with_items(
                "File",
                true,
                &[
                    &new_job,
                    &new_client,
                    &new_identity,
                    &sep(),
                    &make,
                    &sep(),
                    &open_pdf,
                    &reveal,
                    &save_pdf,
                    &sep(),
                    &export,
                    &choose,
                    &show_data,
                    &sep(),
                    &close,
                ],
            )
            .unwrap();
            let edit_menu = Submenu::with_items(
                "Edit",
                true,
                &[
                    &cut,
                    &copy,
                    &paste,
                    &select_all,
                    &sep(),
                    &duplicate,
                    &delete,
                    &sep(),
                    &find,
                ],
            )
            .unwrap();
            let view_menu = Submenu::with_items(
                "View",
                true,
                &[
                    &jobs,
                    &invoices,
                    &clients,
                    &you,
                    &sep(),
                    &preview,
                    &sep(),
                    &PredefinedMenuItem::fullscreen(None),
                ],
            )
            .unwrap();
            let invoice_menu =
                Submenu::with_items("Invoice", true, &[&paid, &unpaid, &void]).unwrap();
            let window_menu = Submenu::with_items(
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(None),
                    &PredefinedMenuItem::maximize(Some("Zoom")),
                    &sep(),
                    &PredefinedMenuItem::bring_all_to_front(None),
                ],
            )
            .unwrap();
            let help_menu = Submenu::with_items("Help", true, &[&website, &report]).unwrap();

            let menu = Menu::with_items(&[
                &app_menu,
                &file_menu,
                &edit_menu,
                &view_menu,
                &invoice_menu,
                &window_menu,
                &help_menu,
            ])
            .unwrap();
            menu.init_for_nsapp();
            window_menu.set_as_windows_menu_for_nsapp();
            help_menu.set_as_help_menu_for_nsapp();

            let (tx, rx) = channel();
            let ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let _ = tx.send(e.id);
                ctx.request_repaint();
            })));

            let ids = vec![
                (new_job.id().clone(), Cmd::NewJob),
                (new_client.id().clone(), Cmd::NewClient),
                (new_identity.id().clone(), Cmd::NewIdentity),
                (make.id().clone(), Cmd::MakeInvoice),
                (open_pdf.id().clone(), Cmd::OpenPdf),
                (reveal.id().clone(), Cmd::RevealPdf),
                (save_pdf.id().clone(), Cmd::SavePdf),
                (export.id().clone(), Cmd::ExportCsv),
                (choose.id().clone(), Cmd::ChooseDataFolder),
                (show_data.id().clone(), Cmd::ShowDataFolder),
                (close.id().clone(), Cmd::Close),
                // Quit closes the window like Close does, so everything is saved.
                (quit.id().clone(), Cmd::Close),
                (find.id().clone(), Cmd::Find),
                (duplicate.id().clone(), Cmd::Duplicate),
                (delete.id().clone(), Cmd::Delete),
                (jobs.id().clone(), Cmd::ShowJobs),
                (invoices.id().clone(), Cmd::ShowInvoices),
                (clients.id().clone(), Cmd::ShowClients),
                (you.id().clone(), Cmd::ShowYou),
                (preview.id().clone(), Cmd::TogglePreview),
                (paid.id().clone(), Cmd::MarkPaid),
                (unpaid.id().clone(), Cmd::MarkUnpaid),
                (void.id().clone(), Cmd::MarkVoid),
                (website.id().clone(), Cmd::Website),
                (report.id().clone(), Cmd::ReportProblem),
                (check_updates.id().clone(), Cmd::CheckUpdates),
                (auto_update.id().clone(), Cmd::ToggleAutoUpdate),
            ];
            let edit = vec![
                (cut.id().clone(), Edit::Cut),
                (copy.id().clone(), Edit::Copy),
                (paste.id().clone(), Edit::Paste),
                (select_all.id().clone(), Edit::SelectAll),
            ];
            NativeMenu {
                _menu: menu,
                ids,
                edit,
                queued: Vec::new(),
                rx,
                state: None,
                make,
                open_pdf,
                reveal,
                save_pdf,
                delete,
                duplicate,
                paid,
                unpaid,
                void,
                jobs,
                invoices,
                clients,
                you,
                preview,
                check_updates,
                auto_update,
            }
        }

        /// Text-editing events for the Edit menu items chosen since the last
        /// frame. Call before the frame runs (eframe's `raw_input_hook`), so text
        /// boxes see them like key presses; other commands wait for `commands`.
        pub fn edit_events(&mut self) -> Vec<egui::Event> {
            let mut out = Vec::new();
            for id in self.rx.try_iter() {
                match self.edit.iter().find(|(i, _)| *i == id) {
                    Some((_, e)) => out.extend(e.event()),
                    None => self.queued.push(id),
                }
            }
            out
        }

        /// Menu commands chosen since the last frame.
        pub fn commands(&mut self) -> Vec<Cmd> {
            let mut ids = std::mem::take(&mut self.queued);
            ids.extend(self.rx.try_iter());
            ids.into_iter()
                .filter_map(|id| self.ids.iter().find(|(i, _)| *i == id).map(|(_, c)| *c))
                .collect()
        }

        /// Brings items' enabled and ticked state up to date (only when it changed).
        pub fn sync(&mut self, s: &MenuState) {
            if self.state.as_ref() == Some(s) {
                return;
            }
            self.make.set_enabled(s.can_make);
            self.open_pdf.set_enabled(s.has_pdf);
            self.reveal.set_enabled(s.has_pdf);
            self.save_pdf.set_enabled(s.invoice);
            self.delete.set_enabled(s.selected);
            self.duplicate.set_enabled(s.can_duplicate);
            self.paid.set_enabled(s.invoice && !s.paid);
            self.unpaid.set_enabled(s.invoice && (s.paid || s.void));
            self.void.set_enabled(s.invoice && !s.void);
            self.jobs.set_checked(s.view == View::Jobs);
            self.invoices.set_checked(s.view == View::Invoices);
            self.clients.set_checked(s.view == View::Clients);
            self.you.set_checked(s.view == View::You);
            self.preview.set_checked(s.preview);
            self.check_updates.set_enabled(!s.checking);
            self.auto_update.set_checked(s.auto_update);
            self.state = Some(s.clone());
        }
    }
}

// --------------------------------------------------------- Windows / Linux

/// Ctrl shortcuts for the in-window menu (macOS gets them from the native menu).
#[cfg(not(target_os = "macos"))]
pub fn shortcuts(ctx: &egui::Context, s: &MenuState) -> Vec<Cmd> {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let ctrl = Modifiers::COMMAND;
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let typing = ctx.memory(|m| m.focused().is_some());
    let table = [
        (ctrl_shift, Key::N, Cmd::NewClient, true),
        (ctrl_shift, Key::R, Cmd::RevealPdf, s.has_pdf),
        (ctrl, Key::N, Cmd::NewJob, true),
        (ctrl, Key::Enter, Cmd::MakeInvoice, s.can_make),
        (ctrl, Key::O, Cmd::OpenPdf, s.has_pdf),
        (ctrl, Key::S, Cmd::SavePdf, s.invoice),
        (ctrl, Key::W, Cmd::Close, true),
        (ctrl, Key::Num1, Cmd::ShowJobs, true),
        (ctrl, Key::Num2, Cmd::ShowInvoices, true),
        (ctrl, Key::Num3, Cmd::ShowClients, true),
        (ctrl, Key::Num4, Cmd::ShowYou, true),
        (ctrl, Key::P, Cmd::TogglePreview, true),
        (ctrl, Key::F, Cmd::Find, true),
        (ctrl, Key::D, Cmd::Duplicate, s.can_duplicate),
        (ctrl, Key::K, Cmd::MarkPaid, s.invoice && !s.paid),
        (ctrl, Key::Backspace, Cmd::Delete, s.selected && !typing),
    ];
    ctx.input_mut(|i| {
        table
            .iter()
            .filter(|(m, k, _, on)| *on && i.consume_shortcut(&KeyboardShortcut::new(*m, *k)))
            .map(|(_, _, c, _)| *c)
            .collect()
    })
}

#[cfg(target_os = "macos")]
pub fn shortcuts(_ctx: &egui::Context, _s: &MenuState) -> Vec<Cmd> {
    Vec::new()
}

/// The in-window menu bar for Windows and Linux.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn menu_bar(ui: &mut egui::Ui, s: &MenuState) -> Vec<Cmd> {
    let mut out = Vec::new();
    let mut item = |ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool, cmd: Cmd| {
        let mut b = egui::Button::new(label);
        if !shortcut.is_empty() {
            b = b.shortcut_text(shortcut);
        }
        if ui.add_enabled(enabled, b).clicked() {
            out.push(cmd);
            ui.close();
        }
    };
    let tick = |on: bool, t: &str| {
        if on {
            format!("✔ {t}")
        } else {
            format!("    {t}")
        }
    };
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            item(ui, "New Job", "Ctrl+N", true, Cmd::NewJob);
            item(ui, "New Client", "Ctrl+Shift+N", true, Cmd::NewClient);
            item(ui, "New Identity", "", true, Cmd::NewIdentity);
            ui.separator();
            item(
                ui,
                "Make Invoice…",
                "Ctrl+Enter",
                s.can_make,
                Cmd::MakeInvoice,
            );
            ui.separator();
            item(ui, "Open PDF", "Ctrl+O", s.has_pdf, Cmd::OpenPdf);
            item(ui, REVEAL_LABEL, "Ctrl+Shift+R", s.has_pdf, Cmd::RevealPdf);
            item(ui, "Save PDF Again", "Ctrl+S", s.invoice, Cmd::SavePdf);
            ui.separator();
            item(ui, "Export Invoices as CSV…", "", true, Cmd::ExportCsv);
            item(ui, "Choose Data Folder…", "", true, Cmd::ChooseDataFolder);
            item(ui, "Show Data Folder", "", true, Cmd::ShowDataFolder);
            ui.separator();
            item(ui, "Exit", "Ctrl+W", true, Cmd::Close);
        });
        ui.menu_button("Edit", |ui| {
            item(ui, "Duplicate", "Ctrl+D", s.can_duplicate, Cmd::Duplicate);
            item(ui, "Delete…", "Ctrl+Backspace", s.selected, Cmd::Delete);
            ui.separator();
            item(ui, "Find…", "Ctrl+F", true, Cmd::Find);
        });
        ui.menu_button("View", |ui| {
            item(
                ui,
                &tick(s.view == View::Jobs, "Jobs"),
                "Ctrl+1",
                true,
                Cmd::ShowJobs,
            );
            item(
                ui,
                &tick(s.view == View::Invoices, "Invoices"),
                "Ctrl+2",
                true,
                Cmd::ShowInvoices,
            );
            item(
                ui,
                &tick(s.view == View::Clients, "Clients"),
                "Ctrl+3",
                true,
                Cmd::ShowClients,
            );
            item(
                ui,
                &tick(s.view == View::You, "You"),
                "Ctrl+4",
                true,
                Cmd::ShowYou,
            );
            ui.separator();
            item(
                ui,
                &tick(s.preview, "Show Preview"),
                "Ctrl+P",
                true,
                Cmd::TogglePreview,
            );
        });
        ui.menu_button("Invoice", |ui| {
            item(
                ui,
                "Mark as Paid",
                "Ctrl+K",
                s.invoice && !s.paid,
                Cmd::MarkPaid,
            );
            item(
                ui,
                "Mark as Unpaid",
                "",
                s.invoice && (s.paid || s.void),
                Cmd::MarkUnpaid,
            );
            item(ui, "Mark as Void", "", s.invoice && !s.void, Cmd::MarkVoid);
        });
        ui.menu_button("Help", |ui| {
            item(ui, "Chit on GitHub", "", true, Cmd::Website);
            item(ui, "Report a Problem", "", true, Cmd::ReportProblem);
            ui.separator();
            item(ui, "Check for Updates…", "", !s.checking, Cmd::CheckUpdates);
            item(
                ui,
                &tick(s.auto_update, "Check Automatically"),
                "",
                true,
                Cmd::ToggleAutoUpdate,
            );
            ui.separator();
            item(ui, "About Chit", "", true, Cmd::About);
        });
    });
    out
}
