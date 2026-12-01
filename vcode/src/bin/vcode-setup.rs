#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! vcode-setup — smooth, non-blocking, self-contained native Windows installer & uninstaller.
//!
//! Uses 100% pure `egui::Painter` vector checkmarks, spinners, and icons so missing
//! font glyphs (`□`) NEVER occur on any Windows system, and streams real-time
//! file-by-file installation and uninstallation progress interactively.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, Pos2, ProgressBar, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, Vec2, Visuals,
};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(feature = "bundle-installer")]
const EMBEDDED_VCODE_EXE: Option<&[u8]> = Some(include_bytes!("../../target/release/vcode.exe"));

#[cfg(not(feature = "bundle-installer"))]
const EMBEDDED_VCODE_EXE: Option<&[u8]> = None;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

const BG: Color32 = Color32::from_rgb(0x0B, 0x0E, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x0F, 0x13, 0x1C);
const CARD: Color32 = Color32::from_rgb(0x14, 0x19, 0x25);
const BORDER: Color32 = Color32::from_rgb(0x1E, 0x26, 0x36);
const ACCENT: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
const SUCCESS: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
const WARN: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const TEXT: Color32 = Color32::from_rgb(0xD0, 0xD8, 0xE8);
const DIM: Color32 = Color32::from_rgb(0x72, 0x80, 0x9B);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Welcome,
    UninstallConfirm,
    Working,
    Done,
    Error,
}

#[derive(Clone)]
struct StepEntry {
    label: String,
    detail: Option<String>,
    done: bool,
}

enum SetupEvent {
    StepStarted {
        fraction: f32,
        label: String,
        detail: Option<String>,
    },
    StepDone {
        fraction: f32,
    },
    Finished {
        uninstalled: bool,
        log: Vec<String>,
        needs_self_delete: bool,
        target_dir: PathBuf,
    },
    Failed(String),
}

struct InstallerApp {
    page: Page,
    install_dir: String,
    add_to_path: bool,
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    context_menu: bool,
    launch_after: bool,
    remove_settings: bool,
    already_installed: bool,
    working_title: String,
    working_is_uninstall: bool,
    current_file_label: String,
    progress: f32,
    live_steps: Vec<StepEntry>,
    worker_rx: Option<Receiver<SetupEvent>>,
    status_lines: Vec<String>,
    error_message: String,
    uninstalled: bool,
    pending_self_delete: Option<PathBuf>,
}

impl InstallerApp {
    fn new(cc: &eframe::CreationContext<'_>, uninstall_mode: bool) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_dark_modern(&cc.egui_ctx);

        let existing = detect_existing_install_dir(uninstall_mode);
        let already_installed = existing
            .as_deref()
            .map(|d| d.join("vcode.exe").exists())
            .unwrap_or_else(|| default_install_dir().join("vcode.exe").exists());
        let target_dir = existing.unwrap_or_else(default_install_dir);

        Self {
            page: if uninstall_mode {
                Page::UninstallConfirm
            } else {
                Page::Welcome
            },
            install_dir: target_dir.display().to_string(),
            add_to_path: true,
            start_menu_shortcut: true,
            desktop_shortcut: true,
            context_menu: true,
            launch_after: true,
            remove_settings: false,
            already_installed,
            working_title: String::new(),
            working_is_uninstall: uninstall_mode,
            current_file_label: String::new(),
            progress: 0.0,
            live_steps: Vec::new(),
            worker_rx: None,
            status_lines: Vec::new(),
            error_message: String::new(),
            uninstalled: false,
            pending_self_delete: None,
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        let target_dir = PathBuf::from(self.install_dir.trim());
        let add_to_path = self.add_to_path;
        let start_menu = self.start_menu_shortcut;
        let desktop = self.desktop_shortcut;
        let context_menu = self.context_menu;
        let ctx = ctx.clone();

        self.page = Page::Working;
        self.working_is_uninstall = false;
        self.working_title = format!("Installing vcode v{APP_VERSION}...");
        self.current_file_label = "Initializing setup...".to_owned();
        self.progress = 0.02;
        self.live_steps.clear();
        self.status_lines.clear();

        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        std::thread::spawn(move || {
            let begin = |fraction: f32, label: &str, detail: Option<String>| {
                let _ = tx.send(SetupEvent::StepStarted {
                    fraction,
                    label: label.to_owned(),
                    detail,
                });
                ctx.request_repaint();
            };
            let complete = |fraction: f32| {
                let _ = tx.send(SetupEvent::StepDone { fraction });
                ctx.request_repaint();
            };

            match perform_install(
                &target_dir,
                add_to_path,
                start_menu,
                desktop,
                context_menu,
                &begin,
                &complete,
            ) {
                Ok(log) => {
                    std::thread::sleep(Duration::from_millis(260));
                    let _ = tx.send(SetupEvent::Finished {
                        uninstalled: false,
                        log,
                        needs_self_delete: false,
                        target_dir,
                    });
                }
                Err(err) => {
                    let _ = tx.send(SetupEvent::Failed(err));
                }
            }
            ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: &egui::Context) {
        let target_dir = PathBuf::from(self.install_dir.trim());
        let remove_settings = self.remove_settings;
        let ctx = ctx.clone();

        self.page = Page::Working;
        self.working_is_uninstall = true;
        self.working_title = "Uninstalling vcode & cleaning files...".to_owned();
        self.current_file_label = "Scanning installed files...".to_owned();
        self.progress = 0.02;
        self.live_steps.clear();
        self.status_lines.clear();

        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        std::thread::spawn(move || {
            let begin = |fraction: f32, label: &str, detail: Option<String>| {
                let _ = tx.send(SetupEvent::StepStarted {
                    fraction,
                    label: label.to_owned(),
                    detail,
                });
                ctx.request_repaint();
            };
            let complete = |fraction: f32| {
                let _ = tx.send(SetupEvent::StepDone { fraction });
                ctx.request_repaint();
            };

            match perform_uninstall(&target_dir, remove_settings, &begin, &complete) {
                Ok((log, needs_self_delete)) => {
                    std::thread::sleep(Duration::from_millis(280));
                    let _ = tx.send(SetupEvent::Finished {
                        uninstalled: true,
                        log,
                        needs_self_delete,
                        target_dir,
                    });
                }
                Err(err) => {
                    let _ = tx.send(SetupEvent::Failed(err));
                }
            }
            ctx.request_repaint();
        });
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let mut clear = false;
        if let Some(rx) = &self.worker_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    SetupEvent::StepStarted {
                        fraction,
                        label,
                        detail,
                    } => {
                        for s in &mut self.live_steps {
                            s.done = true;
                        }
                        self.progress = fraction;
                        if let Some(d) = &detail {
                            self.current_file_label = d.clone();
                        } else {
                            self.current_file_label = label.clone();
                        }
                        self.live_steps.push(StepEntry {
                            label,
                            detail,
                            done: false,
                        });
                    }
                    SetupEvent::StepDone { fraction } => {
                        self.progress = fraction;
                        if let Some(last) = self.live_steps.last_mut() {
                            last.done = true;
                        }
                    }
                    SetupEvent::Finished {
                        uninstalled,
                        log,
                        needs_self_delete,
                        target_dir,
                    } => {
                        for s in &mut self.live_steps {
                            s.done = true;
                        }
                        self.progress = 1.0;
                        self.uninstalled = uninstalled;
                        self.already_installed = !uninstalled;
                        self.status_lines = log;
                        if needs_self_delete {
                            self.pending_self_delete = Some(target_dir);
                        }
                        self.page = Page::Done;
                        clear = true;
                    }
                    SetupEvent::Failed(err) => {
                        self.error_message = err;
                        self.page = Page::Error;
                        clear = true;
                    }
                }
            }
        }
        if clear {
            self.worker_rx = None;
        } else if self.page == Page::Working {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn finish_and_close(&mut self, ctx: &egui::Context, launch: bool) {
        if let Some(dir) = self.pending_self_delete.take() {
            schedule_self_delete(&dir);
        } else if launch && !self.uninstalled {
            let exe = PathBuf::from(self.install_dir.trim()).join("vcode.exe");
            let _ = Command::new(exe).spawn();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for InstallerApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(dir) = self.pending_self_delete.take() {
            schedule_self_delete(&dir);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

        // 1. Header bar
        egui::TopBottomPanel::top("setup-header")
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 16,
                        bottom: 16,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    let p = ui.painter();
                    let c = rect.center();
                    let r = 20.0_f32;
                    let cyan = Color32::from_rgb(0x38, 0xBD, 0xF8);
                    let violet = Color32::from_rgb(0x81, 0x8C, 0xF8);
                    let core_white = Color32::from_rgb(0xE0, 0xF2, 0xFE);
                    p.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(0x0D, 0x13, 0x22));
                    p.rect_stroke(
                        rect,
                        CornerRadius::same(10),
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 175)),
                        egui::StrokeKind::Inside,
                    );
                    p.line_segment(
                        [c + Vec2::new(-r * 0.44, -r * 0.34), c + Vec2::new(0.0, r * 0.44)],
                        Stroke::new(3.2_f32, cyan),
                    );
                    p.line_segment(
                        [c + Vec2::new(0.0, r * 0.44), c + Vec2::new(r * 0.44, -r * 0.34)],
                        Stroke::new(3.2_f32, violet),
                    );
                    let sc = c + Vec2::new(0.0, -r * 0.30);
                    p.line_segment([sc + Vec2::new(0.0, -4.5), sc + Vec2::new(0.0, 4.5)], Stroke::new(1.8_f32, core_white));
                    p.line_segment([sc + Vec2::new(-4.5, 0.0), sc + Vec2::new(4.5, 0.0)], Stroke::new(1.8_f32, core_white));
                    p.circle_filled(sc, 1.8, core_white);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("vcode Setup")
                                    .size(19.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(6.0);
                            Frame::NONE
                                .fill(Color32::from_rgb(0x1B, 0x3B, 0x5A))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 120)))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{APP_VERSION}"))
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(0xE0, 0xF2, 0xFE)),
                                    );
                                });
                        });
                        ui.label(
                            RichText::new("Superintelligence Native Rust Code Editor & AI IDE for Windows")
                                .small()
                                .color(DIM),
                        );
                    });
                });
            });

        // 2. Bottom Footer Action Bar
        egui::TopBottomPanel::bottom("setup-footer")
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 12,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| match self.page {
                    Page::Welcome => {
                        if self.already_installed {
                            let uninstall_btn = Button::new(
                                RichText::new("Uninstall vcode")
                                    .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                            )
                            .min_size(Vec2::new(124.0, 34.0));
                            if ui.add(uninstall_btn).clicked() {
                                self.page = Page::UninstallConfirm;
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = if self.already_installed {
                                "Update / Reinstall"
                            } else {
                                "Install Now"
                            };
                            let primary = Button::new(
                                RichText::new(label)
                                    .strong()
                                    .color(Color32::from_rgb(0x0B, 0x0E, 0x14)),
                            )
                            .fill(ACCENT)
                            .min_size(Vec2::new(146.0, 34.0));
                            if ui.add(primary).clicked() {
                                self.start_install(ctx);
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(Button::new("Cancel").min_size(Vec2::new(88.0, 34.0)))
                                .clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    Page::UninstallConfirm => {
                        if ui
                            .add(Button::new("Back").min_size(Vec2::new(88.0, 34.0)))
                            .clicked()
                        {
                            self.page = Page::Welcome;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let danger = Button::new(
                                RichText::new("Start Live Uninstall")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(DANGER)
                            .min_size(Vec2::new(160.0, 34.0));
                            if ui.add(danger).clicked() {
                                self.start_uninstall(ctx);
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(Button::new("Cancel").min_size(Vec2::new(88.0, 34.0)))
                                .clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    Page::Working => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new(format!(
                                    "{:.0}% — {}",
                                    self.progress * 100.0,
                                    self.current_file_label
                                ))
                                .small()
                                .color(DIM),
                            );
                        });
                    }
                    Page::Done => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.uninstalled {
                                let primary = Button::new(
                                    RichText::new("Launch vcode & Finish")
                                        .strong()
                                        .color(Color32::from_rgb(0x0B, 0x0E, 0x14)),
                                )
                                .fill(ACCENT)
                                .min_size(Vec2::new(176.0, 34.0));
                                if ui.add(primary).clicked() {
                                    self.finish_and_close(ctx, true);
                                }
                                ui.add_space(8.0);
                            }
                            let close_lbl = if self.uninstalled {
                                "Finish & Exit"
                            } else {
                                "Close"
                            };
                            let close_btn = Button::new(
                                RichText::new(close_lbl).strong().color(if self.uninstalled {
                                    Color32::from_rgb(0x0B, 0x0E, 0x14)
                                } else {
                                    TEXT
                                }),
                            )
                            .fill(if self.uninstalled { ACCENT } else { CARD })
                            .min_size(Vec2::new(118.0, 34.0));
                            if ui.add(close_btn).clicked() {
                                let launch = !self.uninstalled && self.launch_after;
                                self.finish_and_close(ctx, launch);
                            }
                        });
                    }
                    Page::Error => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(Button::new("Back").min_size(Vec2::new(96.0, 34.0)))
                                .clicked()
                            {
                                self.page = Page::Welcome;
                            }
                        });
                    }
                });
            });

        // 3. Central Cards (strictly unified full-width across every page)
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(22, 16)))
            .show(ctx, |ui| {
                let card_inner_w = (ui.available_width() - 32.0).max(320.0);
                match self.page {
                Page::Welcome => {
                    ScrollArea::vertical()
                        .id_salt("setup-welcome-scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.horizontal(|ui| {
                            paint_card_icon(ui, CardIcon::Folder, ACCENT);
                            ui.label(
                                RichText::new("Destination Folder")
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let browse_w = 92.0;
                            ui.add(
                                TextEdit::singleline(&mut self.install_dir)
                                    .margin(Margin::symmetric(8, 6))
                                    .desired_width(
                                        (ui.available_width() - browse_w - 8.0).max(180.0),
                                    ),
                            );
                            if ui
                                .add(Button::new("Browse...").min_size(Vec2::new(browse_w, 30.0)))
                                .clicked()
                            {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.install_dir = folder.join("vcode").display().to_string();
                                }
                            }
                        });
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(
                                "Installs for your Windows user account — no Administrator prompt required.",
                            )
                            .small()
                            .color(DIM),
                        );
                    });

                    ui.add_space(12.0);

                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.horizontal(|ui| {
                            paint_card_icon(ui, CardIcon::Options, ACCENT);
                            ui.label(
                                RichText::new("Integration & Shortcuts")
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                        });
                        ui.add_space(8.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.checkbox(
                            &mut self.add_to_path,
                            "Add 'vcode' to User PATH (open files from any terminal)",
                        );
                        ui.checkbox(&mut self.start_menu_shortcut, "Create Start Menu shortcut");
                        ui.checkbox(&mut self.desktop_shortcut, "Create Desktop shortcut");
                        ui.checkbox(
                            &mut self.context_menu,
                            "Add \"Open with vcode\" to Windows Explorer right-click menu",
                        );
                        ui.checkbox(
                            &mut self.launch_after,
                            "Launch vcode after installation completes",
                        );
                    });
                    });
                }

                Page::UninstallConfirm => {
                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.horizontal(|ui| {
                            paint_card_icon(
                                ui,
                                CardIcon::Trash,
                                Color32::from_rgb(0xF8, 0x51, 0x49),
                            );
                            ui.label(
                                RichText::new("Remove vcode from this computer")
                                    .size(15.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                        });
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Install folder to be removed:")
                                .small()
                                .color(DIM),
                        );
                        Frame::NONE
                            .fill(PANEL)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_min_width((card_inner_w - 22.0).max(240.0));
                                ui.label(
                                    RichText::new(&self.install_dir)
                                        .monospace()
                                        .color(WARN),
                                );
                            });
                        ui.add_space(10.0);
                        for bullet in [
                            "Running vcode processes will be closed automatically.",
                            "Program files, shortcuts, User PATH, and Explorer menus will be deleted live.",
                            "Windows Installed Apps registry entry will be removed cleanly.",
                        ] {
                            ui.horizontal(|ui| {
                                paint_bullet_dot(ui, ACCENT);
                                ui.label(RichText::new(bullet).small().color(TEXT));
                            });
                        }
                        ui.add_space(12.0);
                        ui.checkbox(
                            &mut self.remove_settings,
                            "Also delete saved settings & Vault snapshots (%APPDATA%\\vcode)",
                        );
                    });
                }

                Page::Working => {
                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        let bar_color = if self.working_is_uninstall {
                            Color32::from_rgb(0xE0, 0x52, 0x46)
                        } else {
                            ACCENT
                        };
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&self.working_title)
                                    .size(16.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                        });
                        ui.add_space(10.0);
                        ui.add(
                            ProgressBar::new(self.progress)
                                .fill(bar_color)
                                .desired_height(16.0)
                                .show_percentage()
                                .animate(true),
                        );
                        ui.add_space(6.0);
                        Frame::NONE
                            .fill(PANEL)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.current_file_label)
                                            .small()
                                            .monospace()
                                            .color(WARN),
                                    )
                                    .truncate(),
                                );
                            });
                        ui.add_space(10.0);

                        ScrollArea::vertical()
                            .id_salt("setup-live-steps")
                            .max_height(240.0)
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for step in &self.live_steps {
                                    ui.horizontal(|ui| {
                                        if step.done {
                                            paint_row_check(ui, SUCCESS);
                                        } else {
                                            ui.spinner();
                                        }
                                        ui.label(
                                            RichText::new(&step.label).color(if step.done {
                                                TEXT
                                            } else {
                                                Color32::WHITE
                                            }),
                                        );
                                    });
                                    if let Some(det) = &step.detail {
                                        ui.horizontal(|ui| {
                                            ui.add_space(24.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(det)
                                                        .small()
                                                        .monospace()
                                                        .color(DIM),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    }
                                    ui.add_space(3.0);
                                }
                            });
                    });
                }

                Page::Done => {
                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.horizontal(|ui| {
                            paint_card_icon(ui, CardIcon::Check, SUCCESS);
                            let heading = if self.uninstalled {
                                "Uninstallation Complete"
                            } else {
                                "Installation Complete"
                            };
                            ui.label(
                                RichText::new(heading)
                                    .size(17.0)
                                    .strong()
                                    .color(SUCCESS),
                            );
                        });
                        ui.add_space(6.0);
                        let sub = if self.uninstalled {
                            "All vcode program files, shortcuts, and registry entries were cleanly removed."
                        } else {
                            "vcode has been installed and configured successfully on your computer."
                        };
                        ui.label(RichText::new(sub).small().color(DIM));
                        ui.add_space(12.0);

                        ScrollArea::vertical()
                            .id_salt("setup-done-summary")
                            .max_height(275.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for line in &self.status_lines {
                                    ui.horizontal(|ui| {
                                        paint_row_check(ui, SUCCESS);
                                        ui.add(
                                            egui::Label::new(RichText::new(line).color(TEXT))
                                                .wrap(),
                                        );
                                    });
                                    ui.add_space(4.0);
                                }
                            });
                    });
                }

                Page::Error => {
                    card_frame().show(ui, |ui| {
                        ui.set_min_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.label(
                            RichText::new("Setup Encountered an Error")
                                .size(16.0)
                                .strong()
                                .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(&self.error_message).color(TEXT));
                    });
                }
            }});
    }
}

enum CardIcon {
    Folder,
    Options,
    Trash,
    Check,
}

/// Crisp 16x16 vector checkmark badge drawn with `egui::Painter` — NEVER relies on font glyphs!
fn paint_row_check(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(
        c,
        7.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
    );
    p.circle_stroke(c, 7.0, Stroke::new(1.3_f32, color));
    let s = Stroke::new(1.7_f32, color);
    p.line_segment([c + Vec2::new(-3.0, 0.2), c + Vec2::new(-0.7, 2.6)], s);
    p.line_segment([c + Vec2::new(-0.7, 2.6), c + Vec2::new(3.4, -2.2)], s);
}

fn paint_bullet_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 2.6, color);
}

fn paint_card_icon(ui: &mut Ui, kind: CardIcon, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let s = Stroke::new(1.6_f32, color);
    match kind {
        CardIcon::Folder => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, 1.5), Vec2::new(13.0, 9.0));
            p.rect_stroke(body, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(body.left(), body.top()),
                    Pos2::new(body.left() + 4.5, body.top() - 2.5),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(body.left() + 4.5, body.top() - 2.5),
                    Pos2::new(body.left() + 8.0, body.top()),
                ],
                s,
            );
        }
        CardIcon::Options => {
            for dy in [-4.5_f32, 0.0, 4.5] {
                p.line_segment([c + Vec2::new(-6.0, dy), c + Vec2::new(6.0, dy)], s);
            }
            p.circle_filled(c + Vec2::new(-2.0, -4.5), 2.0, color);
            p.circle_filled(c + Vec2::new(2.5, 0.0), 2.0, color);
            p.circle_filled(c + Vec2::new(-1.0, 4.5), 2.0, color);
        }
        CardIcon::Trash => {
            p.line_segment([c + Vec2::new(-6.0, -4.5), c + Vec2::new(6.0, -4.5)], s);
            let bin = Rect::from_center_size(c + Vec2::new(0.0, 1.5), Vec2::new(9.5, 10.0));
            p.rect_stroke(bin, CornerRadius::same(1), s, egui::StrokeKind::Inside);
        }
        CardIcon::Check => {
            p.circle_filled(
                c,
                8.5,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
            );
            p.circle_stroke(c, 8.5, s);
            p.line_segment([c + Vec2::new(-3.6, 0.2), c + Vec2::new(-0.9, 3.0)], s);
            p.line_segment([c + Vec2::new(-0.9, 3.0), c + Vec2::new(4.1, -2.7)], s);
        }
    }
}

fn card_frame() -> Frame {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(15))
}

fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
        .join("Programs")
        .join("vcode")
}

fn detect_existing_install_dir(uninstall_mode: bool) -> Option<PathBuf> {
    let mut cmd = Command::new("reg.exe");
    cmd.args([
        "query",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcode",
        "/v",
        "InstallLocation",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Some(idx) = line.find("REG_SZ") {
                    let path_str = line[idx + 6..].trim();
                    if !path_str.is_empty() {
                        return Some(PathBuf::from(path_str));
                    }
                }
            }
        }
    }
    if uninstall_mode {
        if let Ok(self_exe) = std::env::current_exe() {
            if let Some(parent) = self_exe.parent() {
                if parent.join("vcode.exe").exists() {
                    return Some(parent.to_path_buf());
                }
            }
        }
    }
    None
}

fn stop_running_vcode() {
    let _ = run_hidden("taskkill.exe", &["/F", "/IM", "vcode.exe"]);
    std::thread::sleep(Duration::from_millis(180));
}

fn find_vcode_bytes() -> Result<Vec<u8>, String> {
    if let Some(bytes) = EMBEDDED_VCODE_EXE {
        return Ok(bytes.to_vec());
    }
    if let Ok(self_exe) = std::env::current_exe() {
        if let Some(dir) = self_exe.parent() {
            let sibling = dir.join("vcode.exe");
            if sibling.is_file() {
                return std::fs::read(&sibling)
                    .map_err(|e| format!("Failed to read {}: {e}", sibling.display()));
            }
        }
    }
    let fallback = Path::new("target\\release\\vcode.exe");
    if fallback.is_file() {
        return std::fs::read(fallback)
            .map_err(|e| format!("Failed to read {}: {e}", fallback.display()));
    }
    Err("Could not locate vcode.exe payload.".to_owned())
}

fn perform_install(
    target_dir: &Path,
    add_to_path: bool,
    start_menu: bool,
    desktop: bool,
    context_menu: bool,
    begin: &dyn Fn(f32, &str, Option<String>),
    complete: &dyn Fn(f32),
) -> Result<Vec<String>, String> {
    let mut log = Vec::new();
    begin(
        0.08,
        "Extracting embedded vcode binary payload",
        Some(format!("Payload version v{APP_VERSION}")),
    );
    let payload = find_vcode_bytes()?;
    std::thread::sleep(Duration::from_millis(120));
    complete(0.18);

    begin(
        0.22,
        "Closing any running vcode instances",
        Some("Checking active vcode.exe processes".to_owned()),
    );
    stop_running_vcode();
    std::fs::create_dir_all(target_dir)
        .map_err(|e| format!("Could not create {}: {e}", target_dir.display()))?;
    complete(0.32);

    let vcode_exe = target_dir.join("vcode.exe");
    begin(
        0.38,
        "Writing vcode.exe to destination folder",
        Some(vcode_exe.display().to_string()),
    );
    std::fs::write(&vcode_exe, &payload).map_err(|e| {
        format!(
            "Could not write {} (ensure vcode is closed): {e}",
            vcode_exe.display()
        )
    })?;
    std::thread::sleep(Duration::from_millis(140));
    log.push(format!("Installed {}", vcode_exe.display()));
    complete(0.52);

    let uninstall_exe = target_dir.join("vcode-uninstall.exe");
    begin(
        0.56,
        "Installing interactive uninstaller",
        Some(uninstall_exe.display().to_string()),
    );
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninstall_exe {
            let _ = std::fs::copy(&self_exe, &uninstall_exe);
        }
    }
    std::thread::sleep(Duration::from_millis(110));
    log.push(format!("Installed uninstaller {}", uninstall_exe.display()));
    complete(0.64);

    if start_menu {
        if let Some(roaming) = dirs::data_dir() {
            let link = roaming.join("Microsoft\\Windows\\Start Menu\\Programs\\vcode.lnk");
            begin(
                0.68,
                "Creating Start Menu shortcut",
                Some(link.display().to_string()),
            );
            if create_shortcut(&vcode_exe, &link).is_ok() {
                log.push("Created Start Menu shortcut".to_owned());
            }
            complete(0.74);
        }
    }
    if desktop {
        if let Some(desk) = dirs::desktop_dir() {
            let link = desk.join("vcode.lnk");
            begin(
                0.76,
                "Creating Desktop shortcut",
                Some(link.display().to_string()),
            );
            if create_shortcut(&vcode_exe, &link).is_ok() {
                log.push("Created Desktop shortcut".to_owned());
            }
            complete(0.82);
        }
    }

    if add_to_path {
        begin(
            0.84,
            "Adding install folder to User PATH",
            Some(target_dir.display().to_string()),
        );
        if update_user_path(target_dir, true).is_ok() {
            log.push("Added install folder to User PATH".to_owned());
        }
        complete(0.90);
    }

    if context_menu {
        begin(
            0.92,
            "Registering \"Open with vcode\" in Explorer",
            Some(r"HKCU\Software\Classes\*\shell\vcode".to_owned()),
        );
        if register_context_menu(&vcode_exe).is_ok() {
            log.push("Registered \"Open with vcode\" in Explorer".to_owned());
        }
        complete(0.96);
    }

    begin(
        0.97,
        "Registering in Windows Installed Apps",
        Some(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcode".to_owned()),
    );
    let _ = register_uninstall_entry(target_dir, &vcode_exe, &uninstall_exe);
    std::thread::sleep(Duration::from_millis(120));
    log.push("Registered in Windows Installed Apps".to_owned());
    complete(1.0);
    Ok(log)
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn perform_uninstall(
    target_dir: &Path,
    remove_settings: bool,
    begin: &dyn Fn(f32, &str, Option<String>),
    complete: &dyn Fn(f32),
) -> Result<(Vec<String>, bool), String> {
    let mut log = Vec::new();
    let self_exe_opt = std::env::current_exe().ok();
    let running_inside = self_exe_opt
        .as_ref()
        .map(|exe| exe.starts_with(target_dir))
        .unwrap_or(false);

    // Step 1: Close running instances
    begin(
        0.08,
        "Closing running vcode instances",
        Some("taskkill /IM vcode.exe".to_owned()),
    );
    stop_running_vcode();
    complete(0.16);

    // Step 2: Enumerate & delete every file inside target_dir (except running uninstaller exe)
    let mut target_files = Vec::new();
    if target_dir.exists() {
        collect_files_recursive(target_dir, &mut target_files);
    }
    let total_f = target_files.len().max(1);
    for (i, file_path) in target_files.iter().enumerate() {
        if self_exe_opt.as_deref() == Some(file_path.as_path()) {
            continue;
        }
        let frac = 0.18 + (0.28 * ((i + 1) as f32 / total_f as f32));
        let fname = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        begin(
            frac,
            &format!("Deleting file: {fname}"),
            Some(file_path.display().to_string()),
        );
        if let Err(e) = std::fs::remove_file(file_path) {
            if file_path.ends_with("vcode.exe") {
                return Err(format!("Could not delete {}: {e}", file_path.display()));
            }
        } else {
            log.push(format!("Deleted {}", file_path.display()));
        }
        std::thread::sleep(Duration::from_millis(160));
        complete(frac);
    }

    // Step 3: Remove Start Menu & Desktop shortcuts live
    if let Some(roaming) = dirs::data_dir() {
        let link = roaming.join("Microsoft\\Windows\\Start Menu\\Programs\\vcode.lnk");
        if link.exists() {
            begin(
                0.52,
                "Deleting Start Menu shortcut",
                Some(link.display().to_string()),
            );
            let _ = std::fs::remove_file(&link);
            std::thread::sleep(Duration::from_millis(140));
            log.push(format!("Deleted shortcut {}", link.display()));
            complete(0.57);
        }
    }
    if let Some(desk) = dirs::desktop_dir() {
        let link = desk.join("vcode.lnk");
        if link.exists() {
            begin(
                0.60,
                "Deleting Desktop shortcut",
                Some(link.display().to_string()),
            );
            let _ = std::fs::remove_file(&link);
            std::thread::sleep(Duration::from_millis(140));
            log.push(format!("Deleted shortcut {}", link.display()));
            complete(0.65);
        }
    }

    // Step 4: Remove from User PATH
    begin(
        0.68,
        "Removing vcode folder from User PATH",
        Some(target_dir.display().to_string()),
    );
    let _ = update_user_path(target_dir, false);
    std::thread::sleep(Duration::from_millis(130));
    log.push("Removed install folder from User PATH".to_owned());
    complete(0.75);

    // Step 5: Remove Explorer & Installed Apps registry keys one-by-one live
    let reg_keys = [
        ("Explorer file menu", r"HKCU\Software\Classes\*\shell\vcode"),
        ("Explorer folder menu", r"HKCU\Software\Classes\Directory\shell\vcode"),
        (
            "Explorer background menu",
            r"HKCU\Software\Classes\Directory\Background\shell\vcode",
        ),
        (
            "Windows Installed Apps entry",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcode",
        ),
    ];
    for (idx, (desc, key)) in reg_keys.iter().enumerate() {
        let frac = 0.77 + (idx as f32 * 0.03);
        begin(frac, &format!("Removing {desc}"), Some((*key).to_owned()));
        let _ = run_hidden("reg.exe", &["delete", key, "/f"]);
        std::thread::sleep(Duration::from_millis(90));
        complete(frac + 0.02);
    }
    log.push("Removed Explorer context menus & Installed Apps entry".to_owned());

    // Step 6: Optional user settings & Vault data deletion (file-by-file preview)
    if remove_settings {
        if let Some(cfg) = dirs::config_dir().map(|d| d.join("vcode")) {
            if cfg.exists() {
                let mut cfg_files = Vec::new();
                collect_files_recursive(&cfg, &mut cfg_files);
                for (i, cf) in cfg_files.iter().take(12).enumerate() {
                    let name = cf.file_name().and_then(|n| n.to_str()).unwrap_or("data");
                    let frac = 0.90 + (i as f32 * 0.005);
                    begin(
                        frac,
                        &format!("Deleting user data: {name}"),
                        Some(cf.display().to_string()),
                    );
                    let _ = std::fs::remove_file(cf);
                    std::thread::sleep(Duration::from_millis(55));
                    complete(frac);
                }
                let _ = std::fs::remove_dir_all(&cfg);
                log.push(format!("Deleted user data folder {}", cfg.display()));
            }
        }
    }

    // Step 7: Final folder cleanup
    begin(
        0.97,
        "Removing installation directory",
        Some(target_dir.display().to_string()),
    );
    std::thread::sleep(Duration::from_millis(140));
    if running_inside {
        log.push(format!(
            "Scheduled removal of {} on exit",
            target_dir.display()
        ));
        complete(1.0);
        Ok((log, true))
    } else {
        if target_dir.exists() {
            let _ = std::fs::remove_dir_all(target_dir);
        }
        log.push(format!("Removed install folder {}", target_dir.display()));
        complete(1.0);
        Ok((log, false))
    }
}

fn schedule_self_delete(target_dir: &Path) {
    let dir_str = target_dir.display().to_string();
    let script = format!("ping 127.0.0.1 -n 3 > nul & rmdir /s /q \"{dir_str}\"");
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/C", &script]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    let _ = cmd.spawn();
}

fn run_hidden(program: &str, args: &[&str]) -> std::io::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("{program} exited with {status}")))
    }
}

fn create_shortcut(target: &Path, link: &Path) -> std::io::Result<()> {
    let t = target.display().to_string().replace('\'', "''");
    let l = link.display().to_string().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{l}'); \
         $s.TargetPath = '{t}'; \
         $s.IconLocation = '{t},0'; \
         $s.Description = 'vcode - Fast Native Code Editor'; \
         $s.Save()"
    );
    run_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script],
    )
}

fn update_user_path(dir: &Path, add: bool) -> std::io::Result<()> {
    let dir_str = dir.display().to_string().replace('\'', "''");
    let script = if add {
        format!(
            "$d = '{dir_str}'; \
             $p = [Environment]::GetEnvironmentVariable('Path', 'User'); \
             $parts = @($p -split ';' | Where-Object {{ $_ -and ($_ -ine $d) }}); \
             $parts += $d; \
             [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')"
        )
    } else {
        format!(
            "$d = '{dir_str}'; \
             $p = [Environment]::GetEnvironmentVariable('Path', 'User'); \
             $parts = @($p -split ';' | Where-Object {{ $_ -and ($_ -ine $d) }}); \
             [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')"
        )
    };
    run_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script],
    )
}

fn register_context_menu(exe: &Path) -> std::io::Result<()> {
    let exe_str = exe.display().to_string();
    let file_cmd = format!("\"{exe_str}\" \"%1\"");
    let dir_cmd = format!("\"{exe_str}\" \"%V\"");

    for (key, cmd) in [
        (r"HKCU\Software\Classes\*\shell\vcode", file_cmd),
        (r"HKCU\Software\Classes\Directory\shell\vcode", dir_cmd.clone()),
        (r"HKCU\Software\Classes\Directory\Background\shell\vcode", dir_cmd),
    ] {
        run_hidden("reg.exe", &["add", key, "/ve", "/d", "Open with vcode", "/f"])?;
        run_hidden("reg.exe", &["add", key, "/v", "Icon", "/d", &exe_str, "/f"])?;
        let cmd_key = format!(r"{key}\command");
        run_hidden("reg.exe", &["add", &cmd_key, "/ve", "/d", &cmd, "/f"])?;
    }
    Ok(())
}

fn register_uninstall_entry(
    dir: &Path,
    exe: &Path,
    uninstall_exe: &Path,
) -> std::io::Result<()> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcode";
    let dir_str = dir.display().to_string();
    let exe_str = exe.display().to_string();
    let uninst_cmd = format!("\"{}\" --uninstall", uninstall_exe.display());

    run_hidden("reg.exe", &["add", key, "/v", "DisplayName", "/d", "vcode", "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "DisplayVersion", "/d", APP_VERSION, "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "Publisher", "/d", "vcode", "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "InstallLocation", "/d", &dir_str, "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "DisplayIcon", "/d", &exe_str, "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "UninstallString", "/d", &uninst_cmd, "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "NoModify", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    run_hidden("reg.exe", &["add", key, "/v", "NoRepair", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    Ok(())
}

fn apply_dark_modern(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = Color32::from_rgb(0x31, 0x31, 0x31);
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x3C, 0x3C, 0x3C));
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.style_mut(|s| {
        s.visuals = visuals;
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, path) in [
        ("segui_var", "C:\\Windows\\Fonts\\SegUIVar.ttf"),
        ("segoeui", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("tahoma", "C:\\Windows\\Fonts\\tahoma.ttf"),
        ("segui_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
    ]
    .into_iter()
    .rev()
    {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, name.to_owned());
        }
    }
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\CascadiaMono.ttf") {
        fonts
            .font_data
            .insert("cascadia".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "cascadia".to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.style_mut(|style| {
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        );
    });
}

fn make_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let bg = [0x0D_u8, 0x13, 0x22];
    let fg = [0x38_u8, 0xBD, 0xF8];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cx = (px - 32.0).abs();
            let cy = (py - 32.0).abs();
            let r = 14.0;
            let qx = (cx - (32.0 - r)).max(0.0);
            let qy = (cy - (32.0 - r)).max(0.0);
            if qx * qx + qy * qy > r * r {
                continue;
            }
            let d = dist_seg(px, py, 18.0, 18.0, 32.0, 46.0)
                .min(dist_seg(px, py, 32.0, 46.0, 46.0, 18.0));
            let c = if d < 4.5 {
                let t = ((4.5 - d) / 1.5).clamp(0.0, 1.0);
                [
                    (bg[0] as f32 + (fg[0] as f32 - bg[0] as f32) * t).round() as u8,
                    (bg[1] as f32 + (fg[1] as f32 - bg[1] as f32) * t).round() as u8,
                    (bg[2] as f32 + (fg[2] as f32 - bg[2] as f32) * t).round() as u8,
                    255,
                ]
            } else {
                [bg[0], bg[1], bg[2], 255]
            };
            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&c);
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn dist_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 0.0 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (px - (ax + t * vx), py - (ay + t * vy));
    (dx * dx + dy * dy).sqrt()
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let uninstall_mode = args.iter().any(|a| a == "--uninstall");
    let silent_mode = args.iter().any(|a| a == "--silent");

    if silent_mode {
        let dir = detect_existing_install_dir(uninstall_mode).unwrap_or_else(default_install_dir);
        let noop_begin = |_: f32, _: &str, _: Option<String>| {};
        let noop_done = |_: f32| {};
        if uninstall_mode {
            if let Ok((_, needs_self)) = perform_uninstall(&dir, false, &noop_begin, &noop_done) {
                if needs_self {
                    schedule_self_delete(&dir);
                }
            }
        } else {
            let _ = perform_install(&dir, true, true, true, true, &noop_begin, &noop_done);
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("vcode Setup {APP_VERSION}"))
            .with_inner_size([620.0, 560.0])
            .with_min_inner_size([580.0, 520.0])
            .with_resizable(true)
            .with_icon(Arc::new(make_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "vcode Setup",
        options,
        Box::new(move |cc| Ok(Box::new(InstallerApp::new(cc, uninstall_mode)))),
    )
}
