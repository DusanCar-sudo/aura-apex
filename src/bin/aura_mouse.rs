#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../mouse.rs"]
mod mouse;
#[path = "../theme.rs"]
mod theme;

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use mouse::MouseState;
use theme::ThemeKind;

struct AuraMouseApp {
    theme_kind: ThemeKind,
    show_themes: bool,
    mark_tex: Option<egui::TextureHandle>,
    mouse: MouseState,
    last_auto_scan: Instant,
    disp_batt: f32,
}

impl AuraMouseApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let theme_kind = ThemeKind::AuraCircle;
        theme::apply(&cc.egui_ctx, theme_kind);
        let mark_tex = theme::load_aura_mark(&cc.egui_ctx);
        let mut mouse = MouseState::default();
        mouse.spawn_refresh();
        Self {
            theme_kind,
            show_themes: false,
            mark_tex,
            mouse,
            last_auto_scan: Instant::now(),
            disp_batt: 0.0,
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        if self.theme_kind != kind {
            self.theme_kind = kind;
            theme::apply(ctx, kind);
        }
    }
}

impl eframe::App for AuraMouseApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.mouse.poll();

        // Auto-refresh battery every 60s
        if self.last_auto_scan.elapsed() >= Duration::from_secs(60) && !self.mouse.busy {
            self.last_auto_scan = Instant::now();
            self.mouse.spawn_refresh();
        }

        let target_batt = self
            .mouse
            .devices
            .iter()
            .find_map(|d| d.battery_pct)
            .unwrap_or(0) as f32;
        self.disp_batt += (target_batt - self.disp_batt) * 0.14;

        let now = ctx.input(|i| i.time);
        if self.mouse.busy || (target_batt - self.disp_batt).abs() > 0.3 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        let p = theme::palette();

        // === LEFT STUDIO RAIL (matching Aura Harness & AURA-APEX) ===
        egui::SidePanel::left("aura-mouse-rail")
            .resizable(false)
            .exact_width(226.0)
            .frame(
                egui::Frame::none()
                    .fill(p.rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(egui::Margin::symmetric(14.0, 14.0)),
            )
            .show(ctx, |ui| {
                // Pinned bottom footer: Theme Studio trigger
                egui::TopBottomPanel::bottom("aura-mouse-rail-footer")
                    .frame(egui::Frame::none().inner_margin(egui::Margin {
                        left: 0.0,
                        right: 0.0,
                        top: 8.0,
                        bottom: 0.0,
                    }))
                    .show_inside(ui, |ui| {
                        let btn = theme::btn_secondary(&format!("Theme: {}", self.theme_kind.label()))
                            .min_width(ui.available_width());
                        if ui.add(btn).clicked() {
                            self.show_themes = !self.show_themes;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("aura circle · v1.1")
                                .monospace()
                                .size(10.0)
                                .color(p.dim),
                        );
                    });

                // 1. Brand Lockup
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, Rounding::same(8.0), p.card);
                    if let Some(tex) = &self.mark_tex {
                        ui.painter().image(
                            tex.id(),
                            rect.shrink(1.5),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        theme::draw_aura_circle_emblem(ui.painter(), rect.center(), 16.0);
                    }
                    ui.painter()
                        .rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, p.border_strong));

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.5;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("AURA").size(16.0).strong().color(p.text));
                            theme::pill_badge(ui, "MOUSE", p.teal);
                        });
                        ui.label(egui::RichText::new("aura circle · studio").size(10.0).color(p.dim));
                    });
                });

                ui.add_space(8.0);
                let (stripe_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.5), egui::Sense::hover());
                theme::draw_slanted_stripes(ui.painter(), Rect::from_min_size(stripe_r.min, Vec2::new(64.0, 4.5)));
                ui.painter().line_segment(
                    [
                        Pos2::new(stripe_r.left() + 72.0, stripe_r.center().y),
                        Pos2::new(stripe_r.right(), stripe_r.center().y),
                    ],
                    Stroke::new(1.0_f32, p.border_subtle),
                );

                ui.add_space(14.0);

                // 2. Live Wireless Battery Radial Ring
                let primary_name = self
                    .mouse
                    .devices
                    .iter()
                    .find(|d| d.battery_pct.is_some())
                    .map(|d| d.name.as_str())
                    .unwrap_or("No BT Battery");
                let has_batt = self.mouse.devices.iter().any(|d| d.battery_pct.is_some());

                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        theme::section_eyebrow(ui, "WIRELESS BATTERY");
                        ui.add_space(6.0);
                        let (ring_r, _) = ui.allocate_exact_size(Vec2::new(108.0, 108.0), egui::Sense::hover());
                        let score_u8 = self.disp_batt.round().clamp(0.0, 100.0) as u8;
                        theme::draw_score_ring(
                            ui.painter(),
                            ring_r.center(),
                            46.0,
                            score_u8,
                            if has_batt { "BATTERY" } else { "NO BT" },
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(primary_name)
                                .size(11.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            egui::RichText::new(if self.mouse.settings.enhance_precision {
                                "Accel: Adaptive"
                            } else {
                                "Accel: Flat (Zero-Lag)"
                            })
                            .size(10.0)
                            .color(p.teal),
                        );
                    });
                });
            });

        // === MAIN STUDIO CANVAS ===
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.bg).inner_margin(egui::Margin::same(0.0)))
            .show(ctx, |ui| {
                // Living Aura Circle studio backdrop
                let full_rect = ui.max_rect();
                theme::draw_studio_backdrop(ui.painter(), full_rect, now as f32);

                // Top studio header bar
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(p.rail.r(), p.rail.g(), p.rail.b(), 220))
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("Aura Mouse").size(17.0).strong().color(p.text));
                                ui.label(
                                    egui::RichText::new("Wireless battery telemetry, flat zero-lag tracking & cursor styles")
                                        .size(11.0)
                                        .color(p.text_sec),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(!self.mouse.busy, theme::btn_primary("Apply Settings"))
                                    .clicked()
                                {
                                    self.mouse.spawn_apply();
                                }
                                if ui
                                    .add_enabled(!self.mouse.busy, theme::btn_secondary("Scan Mice"))
                                    .clicked()
                                {
                                    self.mouse.spawn_refresh();
                                }
                            });
                        });
                    });

                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                    .show(ui, |ui| {
                        mouse::show_mouse_ui(ui, &mut self.mouse);
                    });
            });

        // Floating 10-Theme Studio Picker
        if self.show_themes {
            let mut open = self.show_themes;
            egui::Window::new("Theme Studio · 10 Worlds")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::Grid::new("mouse-theme-grid").spacing([8.0, 6.0]).show(ui, |ui| {
                        for (i, kind) in ThemeKind::ALL.iter().enumerate() {
                            let active = self.theme_kind == *kind;
                            let btn = if active {
                                theme::btn_teal(kind.label()).min_width(150.0)
                            } else {
                                theme::btn_secondary(kind.label()).min_width(150.0)
                            };
                            if ui.add(btn).clicked() {
                                self.set_theme(ctx, *kind);
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                });
            self.show_themes = open;
        }
    }
}

fn main() -> eframe::Result<()> {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([920.0, 660.0])
        .with_min_inner_size([720.0, 520.0])
        .with_app_id("aura-mouse")
        .with_title("AURA-MOUSE · Aura Circle Studio");

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "AURA-MOUSE",
        native_options,
        Box::new(|cc| Ok(Box::new(AuraMouseApp::new(cc)))),
    )
}
