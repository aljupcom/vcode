#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Self-contained native Windows GUI Installer & Uninstaller for vcode Studio.
//! Embeds BOTH `vcode-studio.exe` AND `WebView2Loader.dll` inside a single binary
//! so users never hit missing-DLL errors or conflicts with classic `vcode`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};
use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, ProgressBar, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, Vec2,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const EMBEDDED_STUDIO_EXE: &[u8] = include_bytes!("../../release/vcode-studio.exe");
const EMBEDDED_WEBVIEW2_DLL: &[u8] = include_bytes!("../../release/WebView2Loader.dll");

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

const BG: Color32 = Color32::from_rgb(0x09, 0x0C, 0x12);
const PANEL: Color32 = Color32::from_rgb(0x0E, 0x12, 0x1B);
const CARD: Color32 = Color32::from_rgb(0x13, 0x19, 0x26);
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

struct StudioSetupApp {
    page: Page,
    install_dir: String,
    already_installed: bool,
    add_to_path: bool,
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    context_menu: bool,
    launch_after: bool,
    remove_settings: bool,
    uninstalled: bool,
    working_is_uninstall: bool,
    working_title: String,
    current_file_label: String,
    progress: f32,
    live_steps: Vec<StepEntry>,
    status_lines: Vec<String>,
    error_message: String,
    pending_self_delete: Option<PathBuf>,
    worker_rx: Option<Receiver<SetupEvent>>,
}

impl StudioSetupApp {
    fn new(cc: &eframe::CreationContext<'_>, uninstall_mode: bool) -> Self {
        install_fonts(&cc.egui_ctx);
        apply_visuals(&cc.egui_ctx);

        let existing = detect_existing_install_dir(uninstall_mode);
        let already_installed = existing.is_some();
        let install_dir = existing
            .unwrap_or_else(default_install_dir)
            .display()
            .to_string();

        Self {
            page: if uninstall_mode {
                Page::UninstallConfirm
            } else {
                Page::Welcome
            },
            install_dir,
            already_installed,
            add_to_path: true,
            start_menu_shortcut: true,
            desktop_shortcut: true,
            context_menu: true,
            launch_after: true,
            remove_settings: false,
            uninstalled: false,
            working_is_uninstall: false,
            working_title: String::new(),
            current_file_label: String::new(),
            progress: 0.0,
            live_steps: Vec::new(),
            status_lines: Vec::new(),
            error_message: String::new(),
            pending_self_delete: None,
            worker_rx: None,
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        let target_dir = PathBuf::from(self.install_dir.trim());
        let add_path = self.add_to_path;
        let start_menu = self.start_menu_shortcut;
        let desktop = self.desktop_shortcut;
        let context = self.context_menu;
        let ctx = ctx.clone();

        self.page = Page::Working;
        self.working_is_uninstall = false;
        self.working_title = if self.already_installed {
            "Updating vcode Studio...".to_owned()
        } else {
            "Installing vcode Studio...".to_owned()
        };
        self.current_file_label = "Preparing installation bundle...".to_owned();
        self.progress = 0.04;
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

            match perform_install(&target_dir, add_path, start_menu, desktop, context, &begin, &complete) {
                Ok(log) => {
                    std::thread::sleep(Duration::from_millis(220));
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
        self.working_title = "Uninstalling vcode Studio...".to_owned();
        self.current_file_label = "Scanning installed files...".to_owned();
        self.progress = 0.04;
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
                    std::thread::sleep(Duration::from_millis(220));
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
                        self.current_file_label = detail.clone().unwrap_or_else(|| label.clone());
                        self.live_steps.push(StepEntry {
                            label,
                            detail,
                            done: false,
                        });
                    }
                    SetupEvent::StepDone { fraction } => {
                        if let Some(last) = self.live_steps.last_mut() {
                            last.done = true;
                        }
                        self.progress = fraction;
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
                        self.status_lines = log;
                        self.already_installed = !uninstalled;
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
        }
        if self.page == Page::Working {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn finish_and_close(&mut self, ctx: &egui::Context, launch: bool) {
        if launch && !self.uninstalled {
            let exe = PathBuf::from(self.install_dir.trim()).join("vcode-studio.exe");
            let _ = Command::new(exe).spawn();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for StudioSetupApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(dir) = self.pending_self_delete.take() {
            schedule_self_delete(&dir);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

        // 1. Header Bar
        egui::TopBottomPanel::top("setup-header")
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 15,
                        bottom: 15,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    paint_quantum_logo(ui, 42.0);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("vcode Studio Setup")
                                    .size(19.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.add_space(6.0);
                            Frame::NONE
                                .fill(Color32::from_rgb(0x16, 0x2F, 0x4A))
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 130),
                                ))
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
                            RichText::new(
                                "All-in-One Installer (vcode-studio.exe + WebView2Loader.dll)",
                            )
                            .small()
                            .color(DIM),
                        );
                    });
                });
            });

        // 2. Footer Bar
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
                                RichText::new("Uninstall vcode Studio")
                                    .color(Color32::from_rgb(0xF8, 0x71, 0x71)),
                            )
                            .min_size(Vec2::new(152.0, 34.0));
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
                                    .color(Color32::from_rgb(0x09, 0x0C, 0x12)),
                            )
                            .fill(ACCENT)
                            .min_size(Vec2::new(148.0, 34.0));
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
                                    RichText::new("Launch vcode Studio")
                                        .strong()
                                        .color(Color32::from_rgb(0x09, 0x0C, 0x12)),
                                )
                                .fill(ACCENT)
                                .min_size(Vec2::new(168.0, 34.0));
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
                                    Color32::from_rgb(0x09, 0x0C, 0x12)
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

        // 3. Central Unified Full-Width Cards
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(22, 16)))
            .show(ctx, |ui| {
                let card_w = (ui.available_width() - 32.0).max(320.0);
                match self.page {
                    Page::Welcome => {
                        ScrollArea::vertical()
                            .id_salt("studio-setup-welcome")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                card_frame().show(ui, |ui| {
                                    ui.set_min_width(card_w);
                                    ui.set_max_width(card_w);
                                    ui.label(
                                        RichText::new("Destination Folder")
                                            .size(14.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let browse_w = 92.0;
                                        ui.add(
                                            TextEdit::singleline(&mut self.install_dir)
                                                .margin(Margin::symmetric(8, 6))
                                                .desired_width(
                                                    (ui.available_width() - browse_w - 8.0)
                                                        .max(180.0),
                                                ),
                                        );
                                        if ui
                                            .add(
                                                Button::new("Browse...")
                                                    .min_size(Vec2::new(browse_w, 30.0)),
                                            )
                                            .clicked()
                                        {
                                            if let Some(folder) =
                                                rfd::FileDialog::new().pick_folder()
                                            {
                                                self.install_dir = folder
                                                    .join("vcode-studio")
                                                    .display()
                                                    .to_string();
                                            }
                                        }
                                    });
                                    ui.add_space(5.0);
                                    ui.label(
                                        RichText::new(
                                            "Bundles vcode-studio.exe + WebView2Loader.dll in one clean folder (no Admin needed).",
                                        )
                                        .small()
                                        .color(DIM),
                                    );
                                });

                                ui.add_space(12.0);

                                card_frame().show(ui, |ui| {
                                    ui.set_min_width(card_w);
                                    ui.set_max_width(card_w);
                                    ui.label(
                                        RichText::new("Integration & Shortcuts")
                                            .size(14.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                    ui.add_space(8.0);
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    ui.checkbox(
                                        &mut self.add_to_path,
                                        "Add 'vcode-studio' to User PATH (run from any terminal)",
                                    );
                                    ui.checkbox(
                                        &mut self.start_menu_shortcut,
                                        "Create Start Menu shortcut",
                                    );
                                    ui.checkbox(
                                        &mut self.desktop_shortcut,
                                        "Create Desktop shortcut",
                                    );
                                    ui.checkbox(
                                        &mut self.context_menu,
                                        "Add \"Open with vcode Studio\" to Windows Explorer right-click menu",
                                    );
                                    ui.checkbox(
                                        &mut self.launch_after,
                                        "Launch vcode Studio after installation completes",
                                    );
                                });
                            });
                    }

                    Page::UninstallConfirm => {
                        card_frame().show(ui, |ui| {
                            ui.set_min_width(card_w);
                            ui.set_max_width(card_w);
                            ui.label(
                                RichText::new("Remove vcode Studio from this computer")
                                    .size(15.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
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
                                    ui.set_min_width((card_w - 22.0).max(240.0));
                                    ui.label(
                                        RichText::new(&self.install_dir)
                                            .monospace()
                                            .color(WARN),
                                    );
                                });
                            ui.add_space(10.0);
                            for bullet in [
                                "Running vcode Studio instances will be closed automatically.",
                                "vcode-studio.exe, WebView2Loader.dll, shortcuts, PATH & Explorer menus will be deleted.",
                                "Windows Installed Apps entry will be cleaned up.",
                            ] {
                                ui.horizontal(|ui| {
                                    paint_bullet_dot(ui, ACCENT);
                                    ui.label(RichText::new(bullet).small().color(TEXT));
                                });
                            }
                            ui.add_space(12.0);
                            ui.checkbox(
                                &mut self.remove_settings,
                                "Also delete saved settings, Vault snapshots & Memory (%APPDATA%\\vcode-studio)",
                            );
                        });
                    }

                    Page::Working => {
                        card_frame().show(ui, |ui| {
                            ui.set_min_width(card_w);
                            ui.set_max_width(card_w);
                            let bar_color = if self.working_is_uninstall {
                                DANGER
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
                            ui.add_space(8.0);
                            ScrollArea::vertical()
                                .id_salt("studio-live-steps")
                                .max_height(260.0)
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
                                            ui.label(RichText::new(&step.label).color(TEXT));
                                        });
                                        if let Some(det) = &step.detail {
                                            ui.horizontal(|ui| {
                                                ui.add_space(24.0);
                                                ui.label(
                                                    RichText::new(det)
                                                        .small()
                                                        .monospace()
                                                        .color(DIM),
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
                            ui.set_min_width(card_w);
                            ui.set_max_width(card_w);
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
                            ui.add_space(10.0);
                            ScrollArea::vertical()
                                .id_salt("studio-done-log")
                                .max_height(280.0)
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
                            ui.set_min_width(card_w);
                            ui.set_max_width(card_w);
                            ui.label(
                                RichText::new("Setup Encountered an Error")
                                    .size(16.0)
                                    .strong()
                                    .color(Color32::from_rgb(0xF8, 0x71, 0x71)),
                            );
                            ui.add_space(8.0);
                            ui.label(RichText::new(&self.error_message).color(TEXT));
                        });
                    }
                }
            });
    }
}

fn paint_quantum_logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.47;
    let cyan = Color32::from_rgb(0x38, 0xBD, 0xF8);
    let violet = Color32::from_rgb(0x81, 0x8C, 0xF8);
    let white = Color32::from_rgb(0xE0, 0xF2, 0xFE);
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
    p.line_segment([sc + Vec2::new(0.0, -4.5), sc + Vec2::new(0.0, 4.5)], Stroke::new(1.8_f32, white));
    p.line_segment([sc + Vec2::new(-4.5, 0.0), sc + Vec2::new(4.5, 0.0)], Stroke::new(1.8_f32, white));
    p.circle_filled(sc, 1.8, white);
}

fn paint_row_check(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(
        c,
        7.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36),
    );
    let s = Stroke::new(1.8_f32, color);
    p.line_segment([c + Vec2::new(-3.2, 0.2), c + Vec2::new(-0.8, 2.7)], s);
    p.line_segment([c + Vec2::new(-0.8, 2.7), c + Vec2::new(3.6, -2.5)], s);
}

fn paint_bullet_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 14.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 2.6, color);
}

fn card_frame() -> Frame {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
}

fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Programs").join("vcode-studio")
    } else {
        PathBuf::from(r"C:\vcode-studio")
    }
}

fn detect_existing_install_dir(uninstall_mode: bool) -> Option<PathBuf> {
    if uninstall_mode {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("vcode-studio.exe").is_file() {
                    return Some(dir.to_path_buf());
                }
            }
        }
    }
    let def = default_install_dir();
    if def.join("vcode-studio.exe").is_file() {
        return Some(def);
    }
    None
}

fn stop_running_studio() {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/IM", "vcode-studio.exe", "/F"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.status();
    std::thread::sleep(Duration::from_millis(350));
}

fn perform_install(
    target_dir: &Path,
    add_path: bool,
    start_menu: bool,
    desktop: bool,
    context: bool,
    begin: &dyn Fn(f32, &str, Option<String>),
    complete: &dyn Fn(f32),
) -> Result<Vec<String>, String> {
    let mut log = Vec::new();

    begin(0.10, "Closing any running vcode Studio instances...", None);
    stop_running_studio();
    complete(0.16);

    begin(
        0.22,
        "Creating installation directory...",
        Some(target_dir.display().to_string()),
    );
    fs::create_dir_all(target_dir).map_err(|e| format!("Could not create folder: {e}"))?;
    complete(0.28);

    // 1. Extract vcode-studio.exe
    let exe_dst = target_dir.join("vcode-studio.exe");
    begin(
        0.38,
        "Installing vcode-studio.exe...",
        Some(exe_dst.display().to_string()),
    );
    fs::write(&exe_dst, EMBEDDED_STUDIO_EXE)
        .map_err(|e| format!("Failed writing vcode-studio.exe: {e}"))?;
    log.push(format!("Installed {}", exe_dst.display()));
    complete(0.54);

    // 2. Extract WebView2Loader.dll right alongside vcode-studio.exe!
    let dll_dst = target_dir.join("WebView2Loader.dll");
    begin(
        0.60,
        "Installing WebView2Loader.dll...",
        Some(dll_dst.display().to_string()),
    );
    fs::write(&dll_dst, EMBEDDED_WEBVIEW2_DLL)
        .map_err(|e| format!("Failed writing WebView2Loader.dll: {e}"))?;
    log.push(format!("Installed {}", dll_dst.display()));
    complete(0.68);

    // 3. Copy self as vcode-studio-uninstall.exe
    let uninst_dst = target_dir.join("vcode-studio-uninstall.exe");
    begin(
        0.72,
        "Installing uninstaller...",
        Some(uninst_dst.display().to_string()),
    );
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninst_dst {
            let _ = fs::copy(&self_exe, &uninst_dst);
        }
    }
    complete(0.76);

    // 4. Shortcuts
    if start_menu {
        begin(0.80, "Creating Start Menu shortcut...", None);
        if let Some(sm) = start_menu_shortcut_path() {
            let _ = create_shortcut(&sm, &exe_dst, target_dir);
            log.push("Created Start Menu shortcut".to_owned());
        }
        complete(0.83);
    }
    if desktop {
        begin(0.85, "Creating Desktop shortcut...", None);
        if let Some(dt) = desktop_shortcut_path() {
            let _ = create_shortcut(&dt, &exe_dst, target_dir);
            log.push("Created Desktop shortcut".to_owned());
        }
        complete(0.88);
    }

    // 5. User PATH
    if add_path {
        begin(0.90, "Adding vcode Studio to User PATH...", None);
        let _ = update_user_path(target_dir, true);
        log.push("Added install folder to User PATH".to_owned());
        complete(0.93);
    }

    // 6. Explorer Context Menu & Installed Apps Registry
    if context {
        begin(0.94, "Registering Windows Explorer context menu...", None);
        let _ = set_context_menu(&exe_dst, true);
        log.push("Registered \"Open with vcode Studio\" in Explorer".to_owned());
        complete(0.97);
    }

    begin(0.98, "Registering in Windows Installed Apps...", None);
    let _ = register_installed_app(target_dir, &exe_dst, &uninst_dst);
    log.push("Registered in Windows Installed Apps".to_owned());
    complete(1.0);

    Ok(log)
}

fn perform_uninstall(
    target_dir: &Path,
    remove_settings: bool,
    begin: &dyn Fn(f32, &str, Option<String>),
    complete: &dyn Fn(f32),
) -> Result<(Vec<String>, bool), String> {
    let mut log = Vec::new();

    begin(0.10, "Closing running vcode Studio instances...", None);
    stop_running_studio();
    complete(0.20);

    for (frac, fname) in [(0.32, "vcode-studio.exe"), (0.45, "WebView2Loader.dll")] {
        let p = target_dir.join(fname);
        if p.exists() {
            begin(frac, &format!("Removing {fname}..."), Some(p.display().to_string()));
            std::thread::sleep(Duration::from_millis(120));
            if fs::remove_file(&p).is_ok() {
                log.push(format!("Removed {}", p.display()));
            }
            complete(frac + 0.08);
        }
    }

    begin(0.60, "Removing Start Menu & Desktop shortcuts...", None);
    if let Some(sm) = start_menu_shortcut_path() {
        if fs::remove_file(&sm).is_ok() {
            log.push("Removed Start Menu shortcut".to_owned());
        }
    }
    if let Some(dt) = desktop_shortcut_path() {
        if fs::remove_file(&dt).is_ok() {
            log.push("Removed Desktop shortcut".to_owned());
        }
    }
    complete(0.70);

    begin(0.75, "Cleaning User PATH & Explorer menus...", None);
    let _ = update_user_path(target_dir, false);
    let _ = set_context_menu(&target_dir.join("vcode-studio.exe"), false);
    let _ = unregister_installed_app();
    log.push("Cleaned User PATH, Explorer menus & Installed Apps entry".to_owned());
    complete(0.88);

    if remove_settings {
        begin(0.90, "Removing saved settings & Vault snapshots...", None);
        if let Ok(appdata) = std::env::var("APPDATA") {
            let cfg = PathBuf::from(appdata).join("vcode-studio");
            if cfg.exists() && fs::remove_dir_all(&cfg).is_ok() {
                log.push(format!("Removed {}", cfg.display()));
            }
        }
        complete(0.95);
    }

    let self_in_target = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p == target_dir))
        .unwrap_or(false);
    if !self_in_target {
        let _ = fs::remove_dir_all(target_dir);
    }
    log.push(format!("Cleaned install folder {}", target_dir.display()));
    complete(1.0);

    Ok((log, self_in_target))
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\vcode Studio.lnk"),
    )
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    let profile = std::env::var("USERPROFILE").ok()?;
    Some(PathBuf::from(profile).join(r"Desktop\vcode Studio.lnk"))
}

fn run_ps(script: &str) -> Result<(), String> {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("PowerShell step failed".to_owned())
    }
}

fn create_shortcut(lnk: &Path, exe: &Path, work_dir: &Path) -> Result<(), String> {
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{},0'; $s.Save()",
        q(lnk),
        q(exe),
        q(work_dir),
        q(exe)
    );
    run_ps(&ps)
}

fn update_user_path(dir: &Path, add: bool) -> Result<(), String> {
    let target = dir.display().to_string().replace('\'', "''");
    let ps = if add {
        format!(
            "$t = '{target}'; $p = [Environment]::GetEnvironmentVariable('Path','User'); $parts = @(); if ($p) {{ $parts = $p.Split(';') | Where-Object {{ $_ -and ($_ -ne $t) }} }}; $parts += $t; [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')"
        )
    } else {
        format!(
            "$t = '{target}'; $p = [Environment]::GetEnvironmentVariable('Path','User'); if ($p) {{ $parts = $p.Split(';') | Where-Object {{ $_ -and ($_ -ne $t) }}; [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User') }}"
        )
    };
    run_ps(&ps)
}

fn run_reg(args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("reg.exe");
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to launch reg.exe: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        return Err(if msg.is_empty() {
            format!("reg.exe exited with {}", out.status)
        } else {
            msg
        });
    }
    Ok(())
}

fn set_context_menu(exe: &Path, enable: bool) -> Result<(), String> {
    let keys = [
        (r"HKCU\Software\Classes\*\shell\vcodeStudio", "\"%1\""),
        (r"HKCU\Software\Classes\Directory\shell\vcodeStudio", "\"%1\""),
        (
            r"HKCU\Software\Classes\Directory\Background\shell\vcodeStudio",
            "\"%V\"",
        ),
    ];
    if enable {
        let exe_s = exe.display().to_string();
        let icon_val = format!("{exe_s},0");
        for (key, arg) in keys {
            let cmd_key = format!(r"{key}\command");
            let cmd_val = format!("\"{exe_s}\" {arg}");
            run_reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", "Open with vcode Studio", "/f"])?;
            run_reg(&["add", key, "/v", "Icon", "/t", "REG_SZ", "/d", &icon_val, "/f"])?;
            run_reg(&["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])?;
        }
    } else {
        for (key, _) in keys {
            let _ = run_reg(&["delete", key, "/f"]);
        }
    }
    Ok(())
}

fn register_installed_app(dir: &Path, exe: &Path, uninst: &Path) -> Result<(), String> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcodeStudio";
    let dir_s = dir.display().to_string();
    let icon_val = format!("{},0", exe.display());
    let uninst_val = format!("\"{}\" --uninstall", uninst.display());
    run_reg(&["add", key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "vcode Studio", "/f"])?;
    run_reg(&["add", key, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", APP_VERSION, "/f"])?;
    run_reg(&["add", key, "/v", "Publisher", "/t", "REG_SZ", "/d", "vcode", "/f"])?;
    run_reg(&["add", key, "/v", "InstallLocation", "/t", "REG_SZ", "/d", &dir_s, "/f"])?;
    run_reg(&["add", key, "/v", "DisplayIcon", "/t", "REG_SZ", "/d", &icon_val, "/f"])?;
    run_reg(&["add", key, "/v", "UninstallString", "/t", "REG_SZ", "/d", &uninst_val, "/f"])?;
    run_reg(&["add", key, "/v", "NoModify", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    run_reg(&["add", key, "/v", "NoRepair", "/t", "REG_DWORD", "/d", "1", "/f"])?;
    Ok(())
}

fn unregister_installed_app() -> Result<(), String> {
    let _ = run_reg(&[
        "delete",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vcodeStudio",
        "/f",
    ]);
    Ok(())
}

fn schedule_self_delete(dir: &Path) {
    let d = dir.display().to_string().replace('\'', "''");
    let ps = format!("Start-Sleep -Seconds 2; Remove-Item -Path '{d}' -Recurse -Force -ErrorAction SilentlyContinue");
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    let _ = cmd.spawn();
}

fn apply_visuals(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = BG;
    v.override_text_color = Some(TEXT);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x1B, 0x24, 0x38);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(v);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoeui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoeui".to_owned());
    }
    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consola".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consola".to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.style_mut(|style| {
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(11.8, FontFamily::Proportional),
        );
    });
}

fn main() -> eframe::Result<()> {
    let uninstall_mode = std::env::args().any(|a| a == "--uninstall");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("vcode Studio Setup {APP_VERSION}"))
            .with_inner_size([620.0, 560.0])
            .with_min_inner_size([560.0, 500.0])
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "vcode Studio Setup",
        options,
        Box::new(move |cc| Ok(Box::new(StudioSetupApp::new(cc, uninstall_mode)))),
    )
}
