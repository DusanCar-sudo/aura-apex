use eframe::egui::{self, Pos2, Rect, Rounding, Stroke, Vec2};

use crate::theme;

pub fn show_brand_page(
    ui: &mut egui::Ui,
    mark_tex: Option<&egui::TextureHandle>,
    on_copy: &mut Option<String>,
) {
    let p = theme::palette();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // Editorial Aura Circle Hero Banner
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // Left: Real Aura Harness Brass Mark + Aura Circle Orbital Medallion
                let (orb_r, _) = ui.allocate_exact_size(Vec2::new(112.0, 112.0), egui::Sense::hover());
                theme::draw_aura_circle_emblem(ui.painter(), orb_r.center(), 52.0);
                if let Some(tex) = mark_tex {
                    // Subtle embedded brass mark badge tucked bottom-right of medallion
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(orb_r.right() - 36.0, orb_r.bottom() - 36.0),
                        Vec2::new(34.0, 34.0),
                    );
                    ui.painter().rect_filled(badge_rect, Rounding::same(8.0), p.bg);
                    ui.painter().image(
                        tex.id(),
                        badge_rect.shrink(2.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    ui.painter().rect_stroke(badge_rect, Rounding::same(8.0), Stroke::new(1.2_f32, p.border_strong));
                }

                ui.add_space(18.0);

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let (sr, _) = ui.allocate_exact_size(Vec2::new(42.0, 11.0), egui::Sense::hover());
                        theme::draw_slanted_stripes(ui.painter(), sr);
                        ui.add_space(6.0);
                        theme::section_eyebrow(ui, "AURA CIRCLE  ·  SYSTEMS & AUTONOMOUS WORKSTATION");
                    });
                    ui.add_space(6.0);
                    // Two-beat headline per BRAND.md §2
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(egui::RichText::new("AURA-APEX.").size(26.0).strong().color(p.text));
                        ui.label(egui::RichText::new("Measured, not guessed.").size(26.0).strong().color(p.teal));
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "One brand for the Aura family: Aura Code, Aura Harness, Aura adOS, Aura Droid, and AURA-APEX. \
                             Native Rust diagnostics, aggressive safe cleanup, real hardware stress audits, and telemetry-aware script generation.",
                        )
                        .size(13.5)
                        .color(p.text_sec),
                    );
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        theme::pill_badge(ui, "AURA CIRCLE", p.accent);
                        theme::pill_badge(ui, "AURA HARNESS", p.teal);
                        theme::pill_badge(ui, "AURA CODE", p.gold);
                        theme::pill_badge(ui, "AURA DROID", p.coral);
                        theme::pill_badge(ui, "MNEMAI MEMORY", p.violet);
                    });
                });
            });
        });

        ui.add_space(12.0);

        // 3 Ecosystem Pillar Cards
        ui.columns(3, |cols| {
            pillar_card(
                &mut cols[0],
                "01  ·  AURA CIRCLE",
                "Closed-loop autonomous stack",
                "Apis, Aura Code, Aura Harness, and Observer share Mnemai memory on your own hardware. Every agent acts transparently and verifies every step.",
                p.teal,
            );
            pillar_card(
                &mut cols[1],
                "02  ·  LOCAL-FIRST PERFORMANCE",
                "Hardware truth before scripts",
                "Real CPU throttling, RAM bandwidth, NVMe IOPS, power draw, and local LLM tok/s benchmarks run directly on bare metal — zero telemetry clouds.",
                p.gold,
            );
            pillar_card(
                &mut cols[2],
                "03  ·  LEANPROIQ ENGINEERING",
                "Custom desktop & AI systems",
                "Need custom diagnostics, local LLM workstations, Android companions, or autonomous multi-agent workflows for your team? Built directly in Rust, Kotlin, and TypeScript.",
                p.coral,
            );
        });

        ui.add_space(12.0);

        // Direct Contact & Links Card
        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    theme::section_eyebrow(ui, "DIRECT ENGINEERING CONTACT");
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new("Build with Aura & LeanProIQ")
                            .size(17.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Workstation tuning, custom Aura deployments, industrial AI, and native cross-platform tools.",
                        )
                        .size(13.0)
                        .color(p.text_sec),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::btn_primary("Copy Email")).clicked() {
                        *on_copy = Some("office@leanproiq.com".into());
                    }
                    if ui.add(theme::btn_secondary("Copy Website")).clicked() {
                        *on_copy = Some("https://leanproiq.com".into());
                    }
                    if ui.add(theme::btn_secondary("Copy Aura Address")).clicked() {
                        *on_copy = Some("aura@leanproiq.com".into());
                    }
                });
            });

            ui.add_space(10.0);
            theme::draw_hairline_stripes(ui, ui.available_width(), 2.0);
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Web:").size(12.0).color(p.dim));
                ui.label(egui::RichText::new("https://leanproiq.com").monospace().size(12.0).color(p.teal));
                ui.add_space(14.0);
                ui.label(egui::RichText::new("Office:").size(12.0).color(p.dim));
                ui.label(egui::RichText::new("office@leanproiq.com").monospace().size(12.0).color(p.text));
                ui.add_space(14.0);
                ui.label(egui::RichText::new("Agent:").size(12.0).color(p.dim));
                ui.label(egui::RichText::new("aura@leanproiq.com").monospace().size(12.0).color(p.gold));
                ui.add_space(14.0);
                ui.label(egui::RichText::new("Build:").size(12.0).color(p.dim));
                ui.label(
                    egui::RichText::new(format!("v1.2  ·  {} / {}", std::env::consts::OS, std::env::consts::ARCH))
                        .monospace()
                        .size(12.0)
                        .color(p.text_sec),
                );
            });
        });
    });
}

fn pillar_card(ui: &mut egui::Ui, eyebrow: &str, title: &str, body: &str, accent: egui::Color32) {
    let p = theme::palette();
    theme::card_frame().show(ui, |ui| {
        let (bar, _) = ui.allocate_exact_size(Vec2::new(28.0, 3.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, Rounding::same(1.5), accent);
        ui.add_space(6.0);
        ui.label(egui::RichText::new(eyebrow).size(10.5).strong().color(accent));
        ui.add_space(3.0);
        ui.label(egui::RichText::new(title).size(15.0).strong().color(p.text));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(body).size(12.5).color(p.text_sec));
    });
}
