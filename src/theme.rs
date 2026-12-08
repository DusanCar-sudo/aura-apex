use std::f32::consts::TAU;
use std::io::Cursor;
use std::sync::RwLock;

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2, Visuals};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    // Classic Aura Family
    AuraCircle,
    AuraNature,
    AtelierPaper,
    // Original Material & Color Worlds
    CopperBasalt,
    KyotoVermilion,
    SaffronIndigo,
    PorcelainCobalt,
    EspressoRose,
    ArcticLime,
    PlumAmber,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 10] = [
        ThemeKind::AuraCircle,
        ThemeKind::AuraNature,
        ThemeKind::AtelierPaper,
        ThemeKind::CopperBasalt,
        ThemeKind::KyotoVermilion,
        ThemeKind::SaffronIndigo,
        ThemeKind::PorcelainCobalt,
        ThemeKind::EspressoRose,
        ThemeKind::ArcticLime,
        ThemeKind::PlumAmber,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ThemeKind::AuraCircle => "aura-circle",
            ThemeKind::AuraNature => "aura-nature",
            ThemeKind::AtelierPaper => "atelier-paper",
            ThemeKind::CopperBasalt => "copper-basalt",
            ThemeKind::KyotoVermilion => "kyoto-vermilion",
            ThemeKind::SaffronIndigo => "saffron-indigo",
            ThemeKind::PorcelainCobalt => "porcelain-cobalt",
            ThemeKind::EspressoRose => "espresso-rose",
            ThemeKind::ArcticLime => "arctic-lime",
            ThemeKind::PlumAmber => "plum-amber",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.id() == id)
            .unwrap_or(ThemeKind::AuraCircle)
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::AuraCircle => "Aura Circle",
            ThemeKind::AuraNature => "Aura Nature",
            ThemeKind::AtelierPaper => "Atelier Paper",
            ThemeKind::CopperBasalt => "Copper Basalt",
            ThemeKind::KyotoVermilion => "Kyoto Vermilion",
            ThemeKind::SaffronIndigo => "Saffron Indigo",
            ThemeKind::PorcelainCobalt => "Porcelain Cobalt",
            ThemeKind::EspressoRose => "Espresso Rose",
            ThemeKind::ArcticLime => "Arctic Lime",
            ThemeKind::PlumAmber => "Plum Amber",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            ThemeKind::AuraCircle => "Obsidian · Warm Ivory",
            ThemeKind::AuraNature => "Forest · Botanical Sage",
            ThemeKind::AtelierPaper => "Light · Cotton Vellum",
            ThemeKind::CopperBasalt => "Basalt · Burnished Copper",
            ThemeKind::KyotoVermilion => "Lacquer · Matcha & Red",
            ThemeKind::SaffronIndigo => "Indigo · Saffron & Ice",
            ThemeKind::PorcelainCobalt => "Light · Klein Cobalt",
            ThemeKind::EspressoRose => "Umber · Rose Gold",
            ThemeKind::ArcticLime => "Titanium · Acid Lime",
            ThemeKind::PlumAmber => "Aubergine · Honey Amber",
        }
    }

    pub fn is_original(self) -> bool {
        !matches!(
            self,
            ThemeKind::AuraCircle | ThemeKind::AuraNature | ThemeKind::AtelierPaper
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color32,
    pub rail: Color32,
    pub card: Color32,
    pub card_elevated: Color32,
    pub field: Color32,
    pub text: Color32,
    pub text_sec: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub teal: Color32,
    pub gold: Color32,
    pub coral: Color32,
    pub violet: Color32,
    pub dark: bool,
}

impl Palette {
    pub fn swatches(self) -> [Color32; 4] {
        [self.accent, self.teal, self.gold, self.coral]
    }
}

/// Const-safe premultiplied RGBA constructor (prevents accidental additive glow when r/g/b > a).
const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let a32 = a as u32;
    Color32::from_rgba_premultiplied(
        ((r as u32 * a32 + 127) / 255) as u8,
        ((g as u32 * a32 + 127) / 255) as u8,
        ((b as u32 * a32 + 127) / 255) as u8,
        a,
    )
}

/// Fixed 4-stripe Aura spectrum (Red, Amber, Green, Cyan) — never themed per BRAND.md §0.
pub const SPECTRUM: [Color32; 4] = [
    Color32::from_rgb(0xE4, 0x31, 0x2B),
    Color32::from_rgb(0xF8, 0xB9, 0x1E),
    Color32::from_rgb(0x2F, 0xAE, 0x4E),
    Color32::from_rgb(0x1A, 0xA6, 0xE0),
];

pub const AURA_CIRCLE: Palette = Palette {
    bg: Color32::from_rgb(0x0B, 0x0B, 0x0E),
    rail: Color32::from_rgb(0x10, 0x10, 0x15),
    card: Color32::from_rgb(0x15, 0x15, 0x1C),
    card_elevated: Color32::from_rgb(0x1D, 0x1D, 0x26),
    field: Color32::from_rgb(0x0D, 0x0D, 0x12),
    text: Color32::from_rgb(0xF7, 0xF5, 0xF0),
    text_sec: Color32::from_rgb(0xA6, 0xA4, 0xB0),
    dim: Color32::from_rgb(0x6E, 0x6D, 0x78),
    accent: Color32::from_rgb(0xF5, 0xEF, 0xE1),
    on_accent: Color32::from_rgb(0x0E, 0x0E, 0x11),
    border_subtle: rgba(255, 255, 255, 26),
    border_strong: rgba(245, 239, 225, 76),
    teal: Color32::from_rgb(0x2D, 0xD4, 0xA8),
    gold: Color32::from_rgb(0xF6, 0xC8, 0x6E),
    coral: Color32::from_rgb(0xF2, 0x4E, 0x3E),
    violet: Color32::from_rgb(0x9B, 0x5C, 0xF6),
    dark: true,
};

pub const AURA_NATURE: Palette = Palette {
    bg: Color32::from_rgb(0x0F, 0x13, 0x0F),
    rail: Color32::from_rgb(0x14, 0x1A, 0x14),
    card: Color32::from_rgb(0x1B, 0x22, 0x1B),
    card_elevated: Color32::from_rgb(0x23, 0x2C, 0x23),
    field: Color32::from_rgb(0x12, 0x16, 0x12),
    text: Color32::from_rgb(0xEB, 0xEE, 0xE6),
    text_sec: Color32::from_rgb(0x9D, 0xA8, 0x9B),
    dim: Color32::from_rgb(0x74, 0x80, 0x72),
    accent: Color32::from_rgb(0xA8, 0xCC, 0x9B),
    on_accent: Color32::from_rgb(0x0F, 0x13, 0x0F),
    border_subtle: rgba(220, 240, 215, 26),
    border_strong: rgba(168, 204, 155, 82),
    teal: Color32::from_rgb(0x4D, 0xCE, 0xA6),
    gold: Color32::from_rgb(0xF2, 0xBF, 0x4F),
    coral: Color32::from_rgb(0xE8, 0x52, 0x4A),
    violet: Color32::from_rgb(0x9A, 0x7A, 0xEC),
    dark: true,
};

pub const ATELIER_PAPER: Palette = Palette {
    bg: Color32::from_rgb(0xF4, 0xEF, 0xDD),
    rail: Color32::from_rgb(0xEB, 0xE4, 0xCE),
    card: Color32::from_rgb(0xFA, 0xF7, 0xEC),
    card_elevated: Color32::from_rgb(0xE5, 0xDE, 0xC4),
    field: Color32::from_rgb(0xF0, 0xEA, 0xD6),
    text: Color32::from_rgb(0x1D, 0x1C, 0x14),
    text_sec: Color32::from_rgb(0x55, 0x52, 0x43),
    dim: Color32::from_rgb(0x7D, 0x78, 0x64),
    accent: Color32::from_rgb(0x1D, 0x1C, 0x14),
    on_accent: Color32::from_rgb(0xFA, 0xF7, 0xEC),
    border_subtle: rgba(29, 28, 20, 34),
    border_strong: rgba(29, 28, 20, 78),
    teal: Color32::from_rgb(0x14, 0x7A, 0x6E),
    gold: Color32::from_rgb(0x9C, 0x6B, 0x08),
    coral: Color32::from_rgb(0xB8, 0x28, 0x22),
    violet: Color32::from_rgb(0x6D, 0x3D, 0xB8),
    dark: false,
};

/// Original #1: Volcanic basalt stone + burnished copper + oxidized verdigris mint.
pub const COPPER_BASALT: Palette = Palette {
    bg: Color32::from_rgb(0x10, 0x11, 0x13),
    rail: Color32::from_rgb(0x15, 0x16, 0x19),
    card: Color32::from_rgb(0x1B, 0x1D, 0x21),
    card_elevated: Color32::from_rgb(0x24, 0x26, 0x2C),
    field: Color32::from_rgb(0x12, 0x13, 0x16),
    text: Color32::from_rgb(0xF4, 0xEE, 0xE6),
    text_sec: Color32::from_rgb(0xAA, 0xA6, 0xA0),
    dim: Color32::from_rgb(0x74, 0x72, 0x70),
    accent: Color32::from_rgb(0xE8, 0x8D, 0x56),
    on_accent: Color32::from_rgb(0x14, 0x0E, 0x0A),
    border_subtle: rgba(232, 141, 86, 34),
    border_strong: rgba(232, 141, 86, 94),
    teal: Color32::from_rgb(0x3E, 0xD6, 0xB5),
    gold: Color32::from_rgb(0xF2, 0xC9, 0x7D),
    coral: Color32::from_rgb(0xEB, 0x5E, 0x55),
    violet: Color32::from_rgb(0x9E, 0x8C, 0xF2),
    dark: true,
};

/// Original #2: Japanese Urushi lacquer charcoal + matcha silk + temple vermilion.
pub const KYOTO_VERMILION: Palette = Palette {
    bg: Color32::from_rgb(0x0E, 0x10, 0x0F),
    rail: Color32::from_rgb(0x14, 0x16, 0x15),
    card: Color32::from_rgb(0x1A, 0x1D, 0x1B),
    card_elevated: Color32::from_rgb(0x23, 0x27, 0x24),
    field: Color32::from_rgb(0x11, 0x13, 0x12),
    text: Color32::from_rgb(0xF5, 0xEA, 0xD6),
    text_sec: Color32::from_rgb(0xA6, 0xA4, 0x98),
    dim: Color32::from_rgb(0x73, 0x73, 0x6A),
    accent: Color32::from_rgb(0xF0, 0x5A, 0x47),
    on_accent: Color32::from_rgb(0xFF, 0xF8, 0xF4),
    border_subtle: rgba(245, 234, 214, 28),
    border_strong: rgba(240, 90, 71, 96),
    teal: Color32::from_rgb(0xB9, 0xD4, 0x8B),
    gold: Color32::from_rgb(0xE8, 0xB9, 0x62),
    coral: Color32::from_rgb(0xF0, 0x5A, 0x47),
    violet: Color32::from_rgb(0xC0, 0x8A, 0xD8),
    dark: true,
};

/// Original #3: Midnight ultramarine velvet + Kashmiri saffron gold + glacial cyan.
pub const SAFFRON_INDIGO: Palette = Palette {
    bg: Color32::from_rgb(0x09, 0x0D, 0x1C),
    rail: Color32::from_rgb(0x0E, 0x14, 0x29),
    card: Color32::from_rgb(0x14, 0x1C, 0x36),
    card_elevated: Color32::from_rgb(0x1C, 0x26, 0x47),
    field: Color32::from_rgb(0x0B, 0x10, 0x22),
    text: Color32::from_rgb(0xF3, 0xF5, 0xFA),
    text_sec: Color32::from_rgb(0x9D, 0xA9, 0xC8),
    dim: Color32::from_rgb(0x66, 0x73, 0x96),
    accent: Color32::from_rgb(0xF7, 0xB5, 0x38),
    on_accent: Color32::from_rgb(0x11, 0x13, 0x1E),
    border_subtle: rgba(140, 175, 255, 32),
    border_strong: rgba(247, 181, 56, 92),
    teal: Color32::from_rgb(0x48, 0xD6, 0xE8),
    gold: Color32::from_rgb(0xF7, 0xB5, 0x38),
    coral: Color32::from_rgb(0xE8, 0x5D, 0x75),
    violet: Color32::from_rgb(0xA4, 0x84, 0xFF),
    dark: true,
};

/// Original #4 (Light): Cool museum alabaster + Yves Klein cobalt + kiln terracotta.
pub const PORCELAIN_COBALT: Palette = Palette {
    bg: Color32::from_rgb(0xF2, 0xF4, 0xF9),
    rail: Color32::from_rgb(0xE8, 0xEC, 0xF5),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_elevated: Color32::from_rgb(0xDF, 0xE6, 0xF4),
    field: Color32::from_rgb(0xEE, 0xF1, 0xF8),
    text: Color32::from_rgb(0x12, 0x18, 0x2B),
    text_sec: Color32::from_rgb(0x48, 0x53, 0x6E),
    dim: Color32::from_rgb(0x76, 0x82, 0x9C),
    accent: Color32::from_rgb(0x1D, 0x4E, 0xD8),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    border_subtle: rgba(18, 24, 43, 30),
    border_strong: rgba(29, 78, 216, 86),
    teal: Color32::from_rgb(0x0E, 0x87, 0x74),
    gold: Color32::from_rgb(0xB8, 0x6B, 0x10),
    coral: Color32::from_rgb(0xD9, 0x4B, 0x34),
    violet: Color32::from_rgb(0x6D, 0x3B, 0xD6),
    dark: false,
};

/// Original #5: Smoked roasted umber + champagne rose gold + pistachio mint.
pub const ESPRESSO_ROSE: Palette = Palette {
    bg: Color32::from_rgb(0x14, 0x10, 0x0E),
    rail: Color32::from_rgb(0x1B, 0x15, 0x13),
    card: Color32::from_rgb(0x23, 0x1C, 0x19),
    card_elevated: Color32::from_rgb(0x2D, 0x24, 0x20),
    field: Color32::from_rgb(0x17, 0x12, 0x10),
    text: Color32::from_rgb(0xFA, 0xF1, 0xEC),
    text_sec: Color32::from_rgb(0xB8, 0xA6, 0x9E),
    dim: Color32::from_rgb(0x82, 0x72, 0x6B),
    accent: Color32::from_rgb(0xE8, 0xA6, 0x98),
    on_accent: Color32::from_rgb(0x1A, 0x11, 0x0E),
    border_subtle: rgba(232, 166, 152, 32),
    border_strong: rgba(232, 166, 152, 92),
    teal: Color32::from_rgb(0x7F, 0xD6, 0xB2),
    gold: Color32::from_rgb(0xF3, 0xCF, 0x7A),
    coral: Color32::from_rgb(0xE8, 0x62, 0x5E),
    violet: Color32::from_rgb(0xC5, 0x92, 0xE8),
    dark: true,
};

/// Original #6: Brushed Nordic titanium + precision acid lime + glacier blue.
pub const ARCTIC_LIME: Palette = Palette {
    bg: Color32::from_rgb(0x0D, 0x11, 0x16),
    rail: Color32::from_rgb(0x12, 0x17, 0x1E),
    card: Color32::from_rgb(0x18, 0x1F, 0x28),
    card_elevated: Color32::from_rgb(0x21, 0x2A, 0x36),
    field: Color32::from_rgb(0x0F, 0x14, 0x1B),
    text: Color32::from_rgb(0xF0, 0xF6, 0xFC),
    text_sec: Color32::from_rgb(0x98, 0xA8, 0xBA),
    dim: Color32::from_rgb(0x64, 0x74, 0x86),
    accent: Color32::from_rgb(0xC6, 0xF2, 0x4B),
    on_accent: Color32::from_rgb(0x0E, 0x14, 0x0B),
    border_subtle: rgba(200, 225, 255, 28),
    border_strong: rgba(198, 242, 75, 90),
    teal: Color32::from_rgb(0x5E, 0xD2, 0xF7),
    gold: Color32::from_rgb(0xF7, 0xC9, 0x48),
    coral: Color32::from_rgb(0xF7, 0x5B, 0x65),
    violet: Color32::from_rgb(0xAE, 0x84, 0xFF),
    dark: true,
};

/// Original #7: Velvet obsidian aubergine + liquid honey amber + electric turquoise.
pub const PLUM_AMBER: Palette = Palette {
    bg: Color32::from_rgb(0x12, 0x0C, 0x17),
    rail: Color32::from_rgb(0x18, 0x11, 0x1F),
    card: Color32::from_rgb(0x20, 0x17, 0x29),
    card_elevated: Color32::from_rgb(0x2B, 0x1F, 0x37),
    field: Color32::from_rgb(0x15, 0x0E, 0x1B),
    text: Color32::from_rgb(0xF8, 0xF2, 0xFC),
    text_sec: Color32::from_rgb(0xB4, 0xA3, 0xC4),
    dim: Color32::from_rgb(0x7A, 0x69, 0x8A),
    accent: Color32::from_rgb(0xF6, 0xB7, 0x3C),
    on_accent: Color32::from_rgb(0x18, 0x10, 0x1C),
    border_subtle: rgba(246, 183, 60, 32),
    border_strong: rgba(246, 183, 60, 92),
    teal: Color32::from_rgb(0x38, 0xDF, 0xC4),
    gold: Color32::from_rgb(0xF6, 0xB7, 0x3C),
    coral: Color32::from_rgb(0xF2, 0x68, 0x88),
    violet: Color32::from_rgb(0xC2, 0x88, 0xFF),
    dark: true,
};

static CURRENT: RwLock<Palette> = RwLock::new(AURA_CIRCLE);

pub fn palette() -> Palette {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

pub fn palette_for(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::AuraCircle => AURA_CIRCLE,
        ThemeKind::AuraNature => AURA_NATURE,
        ThemeKind::AtelierPaper => ATELIER_PAPER,
        ThemeKind::CopperBasalt => COPPER_BASALT,
        ThemeKind::KyotoVermilion => KYOTO_VERMILION,
        ThemeKind::SaffronIndigo => SAFFRON_INDIGO,
        ThemeKind::PorcelainCobalt => PORCELAIN_COBALT,
        ThemeKind::EspressoRose => ESPRESSO_ROSE,
        ThemeKind::ArcticLime => ARCTIC_LIME,
        ThemeKind::PlumAmber => PLUM_AMBER,
    }
}

/// Load crisp system sans + monospace fonts ahead of egui's bundled fallbacks.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut changed = false;

    let sans_candidates = [
        "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
        "/usr/share/fonts/inter/Inter-Regular.ttf",
        "/usr/share/fonts/TTF/Inter-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
    ];
    for path in sans_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("aura-sans".into(), egui::FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.insert(0, "aura-sans".into());
            }
            changed = true;
            break;
        }
    }

    let mono_candidates = [
        "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("aura-mono".into(), egui::FontData::from_owned(bytes));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.insert(0, "aura-mono".into());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.push("aura-mono".into());
            }
            changed = true;
            break;
        }
    }

    if changed {
        ctx.set_fonts(fonts);
    }
}

pub fn apply(ctx: &egui::Context, kind: ThemeKind) {
    let p = palette_for(kind);
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = p;

    let mut style = (*ctx.style()).clone();
    style.animation_time = 0.11;
    style.interaction.selectable_labels = true;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(14.0);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;

    style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(10.5));
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(12.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(11.5));
    style.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(11.0));
    style.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(16.0));

    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    v.override_text_color = None;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.card;
    v.code_bg_color = p.field;
    v.hyperlink_color = p.teal;
    v.selection.bg_fill = p.accent.gamma_multiply(0.24);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.window_rounding = Rounding::same(12.0);
    v.window_stroke = Stroke::new(1.0_f32, p.border_strong);

    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.field;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.noninteractive.rounding = Rounding::same(7.0);

    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.rounding = Rounding::same(7.0);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = p.card_elevated;
    v.widgets.hovered.weak_bg_fill = p.card_elevated;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.rounding = Rounding::same(7.0);
    v.widgets.hovered.expansion = 0.4;

    v.widgets.active.bg_fill = p.field;
    v.widgets.active.weak_bg_fill = p.field;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.active.rounding = Rounding::same(7.0);
    v.widgets.active.expansion = -1.8;

    style.visuals = v;
    ctx.set_style(style);
}

/// Decode the embedded Aura Harness brass emblem (`assets/mark.png`) once into RGBA.
fn decode_mark_rgba() -> Option<(usize, usize, Vec<u8>)> {
    let bytes: &[u8] = include_bytes!("../assets/mark.png");
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let w = info.width as usize;
    let h = info.height as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(w * h * 4);
            for chunk in raw.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(w * h * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return None,
    };
    Some((w, h, rgba))
}

pub fn load_aura_mark(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let (w, h, rgba) = decode_mark_rgba()?;
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    Some(ctx.load_texture("aura-harness-mark", img, egui::TextureOptions::LINEAR))
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let (w, h, rgba) = decode_mark_rgba()?;
    Some(egui::IconData {
        rgba,
        width: w as u32,
        height: h as u32,
    })
}

pub fn card_frame() -> egui::Frame {
    let p = palette();
    let shadow = if p.dark {
        egui::epaint::Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 14.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 56),
        }
    } else {
        egui::epaint::Shadow {
            offset: Vec2::new(0.0, 2.0),
            blur: 10.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(15, 20, 35, 18),
        }
    };
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .rounding(Rounding::same(11.0))
        .inner_margin(egui::Margin::same(15.0))
        .shadow(shadow)
}

pub fn inset_frame() -> egui::Frame {
    let p = palette();
    egui::Frame::none()
        .fill(p.field)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .rounding(Rounding::same(8.5))
        .inner_margin(egui::Margin::same(10.0))
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let p = palette();
    let fill = if p.dark {
        color.gamma_multiply(0.16)
    } else {
        color.gamma_multiply(0.12)
    };
    let stroke = color.gamma_multiply(if p.dark { 0.42 } else { 0.36 });
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(99.0))
        .inner_margin(egui::Margin::symmetric(8.5, 2.5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(10.5).strong());
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Teal,
    Chip { active: bool, accent_teal: bool, mono: bool },
    Small,
}

/// Real 3D hardware-instrument keycap button with visible bevel plinth, top specular catchlight,
/// smooth hover glow, and a guaranteed 280ms mechanical push-in + spring-back + pulse ring.
pub struct TactileButton {
    label: String,
    kind: BtnKind,
    min_width: Option<f32>,
    text_override: Option<Color32>,
}

impl TactileButton {
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = Some(w);
        self
    }

    pub fn text_color(mut self, c: Color32) -> Self {
        self.text_override = Some(c);
        self
    }
}

pub fn btn_primary(label: impl Into<String>) -> TactileButton {
    TactileButton {
        label: label.into(),
        kind: BtnKind::Primary,
        min_width: None,
        text_override: None,
    }
}

pub fn btn_secondary(label: impl Into<String>) -> TactileButton {
    TactileButton {
        label: label.into(),
        kind: BtnKind::Secondary,
        min_width: None,
        text_override: None,
    }
}

pub fn btn_teal(label: impl Into<String>) -> TactileButton {
    TactileButton {
        label: label.into(),
        kind: BtnKind::Teal,
        min_width: None,
        text_override: None,
    }
}

pub fn btn_chip(label: impl Into<String>, active: bool, accent_teal: bool, mono: bool) -> TactileButton {
    TactileButton {
        label: label.into(),
        kind: BtnKind::Chip {
            active,
            accent_teal,
            mono,
        },
        min_width: None,
        text_override: None,
    }
}

pub fn btn_small(label: impl Into<String>) -> TactileButton {
    TactileButton {
        label: label.into(),
        kind: BtnKind::Small,
        min_width: None,
        text_override: None,
    }
}

fn darken(c: Color32, factor: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c.r() as f32 * factor).clamp(0.0, 255.0) as u8,
        (c.g() as f32 * factor).clamp(0.0, 255.0) as u8,
        (c.b() as f32 * factor).clamp(0.0, 255.0) as u8,
        c.a(),
    )
}

fn lighten(c: Color32, add: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(add),
        c.g().saturating_add(add),
        c.b().saturating_add(add),
        c.a(),
    )
}

impl egui::Widget for TactileButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let p = palette();
        let enabled = ui.is_enabled();

        let (font_id, pad_x, pad_y, depth, rounding) = match self.kind {
            BtnKind::Primary | BtnKind::Teal => (FontId::proportional(12.6), 14.0, 6.5, 3.4_f32, 8.0_f32),
            BtnKind::Secondary => (FontId::proportional(12.2), 12.0, 6.0, 3.0_f32, 8.0_f32),
            BtnKind::Chip { mono, .. } => (
                if mono {
                    FontId::monospace(11.0)
                } else {
                    FontId::proportional(11.6)
                },
                10.0,
                4.5,
                2.5_f32,
                6.5_f32,
            ),
            BtnKind::Small => (FontId::proportional(11.4), 9.0, 4.0, 2.2_f32, 6.0_f32),
        };

        let (base_cap, base_plinth, base_fg, ring_col) = match self.kind {
            BtnKind::Primary => (
                p.accent,
                darken(p.accent, if p.dark { 0.62 } else { 0.55 }),
                p.on_accent,
                p.teal,
            ),
            BtnKind::Teal => (
                p.teal,
                darken(p.teal, 0.52),
                if p.dark { Color32::from_rgb(10, 14, 14) } else { Color32::WHITE },
                p.accent,
            ),
            BtnKind::Secondary => (
                if p.dark {
                    lighten(p.card_elevated, 7)
                } else {
                    p.card
                },
                if p.dark {
                    Color32::from_rgb(5, 5, 8)
                } else {
                    darken(p.card_elevated, 0.78)
                },
                p.text,
                p.teal,
            ),
            BtnKind::Chip {
                active,
                accent_teal,
                ..
            } => {
                if active {
                    let cap = if accent_teal { p.teal } else { p.accent };
                    let fg = if accent_teal {
                        if p.dark { Color32::from_rgb(10, 14, 14) } else { Color32::WHITE }
                    } else {
                        p.on_accent
                    };
                    (cap, darken(cap, 0.56), fg, p.accent)
                } else {
                    (
                        if p.dark {
                            lighten(p.card, 6)
                        } else {
                            p.card
                        },
                        if p.dark {
                            Color32::from_rgb(6, 6, 9)
                        } else {
                            darken(p.card_elevated, 0.80)
                        },
                        p.text_sec,
                        p.teal,
                    )
                }
            }
            BtnKind::Small => (
                if p.dark {
                    lighten(p.card, 8)
                } else {
                    p.card
                },
                if p.dark {
                    Color32::from_rgb(6, 6, 9)
                } else {
                    darken(p.card_elevated, 0.80)
                },
                p.text_sec,
                p.teal,
            ),
        };

        let fg = self.text_override.unwrap_or(base_fg);
        let txt_col = if enabled {
            fg
        } else if p.dark {
            fg.gamma_multiply(0.48)
        } else {
            p.dim
        };
        let galley = ui.painter().layout_no_wrap(self.label, font_id, txt_col);
        let desired_w = (galley.size().x + pad_x * 2.0).max(self.min_width.unwrap_or(0.0));
        let desired_h = galley.size().y + pad_y * 2.0 + depth;

        let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(desired_w, desired_h), egui::Sense::click());
        if enabled {
            resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }

        let click_id = resp.id.with("tactile-click-ts");
        let now = ui.ctx().input(|i| i.time);
        if resp.clicked() && enabled {
            ui.ctx().data_mut(|d| d.insert_temp(click_id, now));
        }

        let last_click: Option<f64> = ui.ctx().data(|d| d.get_temp(click_id));
        let click_age = last_click.map(|t| (now - t) as f32).unwrap_or(99.0);
        let click_pulse = if click_age >= 0.0 && click_age < 0.28 {
            ui.ctx().request_repaint();
            if click_age < 0.095 {
                (click_age / 0.095).clamp(0.0, 1.0)
            } else {
                (1.0 - (click_age - 0.095) / 0.145).clamp(0.0, 1.0)
            }
        } else {
            0.0
        };
        let ring_progress = if click_age >= 0.0 && click_age < 0.30 {
            Some((click_age / 0.30).clamp(0.0, 1.0))
        } else {
            None
        };

        let held_t = ui.ctx().animate_bool_with_time(
            resp.id.with("tactile-hold"),
            enabled && resp.is_pointer_button_down_on(),
            0.06,
        );
        let hover_t = ui.ctx().animate_bool_with_time(
            resp.id.with("tactile-hover"),
            enabled && resp.hovered(),
            0.10,
        );

        let press_t = held_t.max(click_pulse);

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let travel = (depth - 0.5) * press_t;

            let shadow_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 0.5, rect.top() + depth + 0.5),
                Pos2::new(rect.right() - 0.5, rect.bottom() + 1.5),
            );
            painter.rect_filled(
                shadow_rect,
                Rounding::same(rounding),
                Color32::from_rgba_unmultiplied(0, 0, 0, if p.dark { 115 } else { 40 }),
            );

            let plinth_rect = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + depth),
                Pos2::new(rect.right(), rect.bottom()),
            );
            let plinth_col = if enabled {
                base_plinth
            } else if p.dark {
                base_plinth.gamma_multiply(0.55)
            } else {
                p.border_subtle
            };
            painter.rect_filled(plinth_rect, Rounding::same(rounding), plinth_col);

            let cap_rect = Rect::from_min_max(
                Pos2::new(rect.left(), rect.top() + travel),
                Pos2::new(rect.right(), rect.bottom() - depth + travel),
            );
            let cap_col = if enabled {
                if hover_t > 0.01 && press_t < 0.2 {
                    lighten(base_cap, (12.0 * hover_t) as u8)
                } else if press_t > 0.1 {
                    darken(base_cap, 1.0 - 0.10 * press_t)
                } else {
                    base_cap
                }
            } else if p.dark {
                base_cap.gamma_multiply(0.38)
            } else {
                p.field
            };
            painter.rect_filled(cap_rect, Rounding::same(rounding), cap_col);

            let spec_alpha = if !enabled {
                12
            } else if matches!(self.kind, BtnKind::Primary | BtnKind::Teal) {
                (115.0 * (1.0 - 0.5 * press_t)) as u8
            } else {
                ((36.0 + 38.0 * hover_t) * (1.0 - 0.5 * press_t)) as u8
            };
            let hi_y = cap_rect.top() + 1.0;
            painter.line_segment(
                [
                    Pos2::new(cap_rect.left() + rounding * 0.65, hi_y),
                    Pos2::new(cap_rect.right() - rounding * 0.65, hi_y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, spec_alpha)),
            );

            let rim_col = if press_t > 0.15 {
                ring_col.gamma_multiply(0.85)
            } else if hover_t > 0.1 {
                p.border_strong
            } else {
                p.border_subtle
            };
            painter.rect_stroke(cap_rect, Rounding::same(rounding), Stroke::new(1.0_f32, rim_col));

            if let Some(t) = ring_progress {
                let expand = 1.0 + t * 5.0;
                let alpha = ((1.0 - t) * (1.0 - t) * 190.0) as u8;
                let pulse_col = Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), alpha);
                painter.rect_stroke(
                    cap_rect.expand(expand),
                    Rounding::same(rounding + expand * 0.5),
                    Stroke::new(1.6_f32, pulse_col),
                );
            }

            let txt_pos = Pos2::new(
                cap_rect.center().x - galley.size().x * 0.5,
                cap_rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(txt_pos, galley, txt_col);
        }

        resp
    }
}

pub fn hint_color(p: Palette) -> Color32 {
    if p.dark {
        Color32::from_rgba_unmultiplied(195, 193, 205, 86)
    } else {
        Color32::from_rgba_unmultiplied(70, 66, 54, 96)
    }
}

/// Whisper-quiet low-opacity placeholder text for TextEdit::hint_text.
pub fn hint(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(hint_color(palette()))
}

pub fn section_eyebrow(ui: &mut egui::Ui, text: &str) {
    let p = palette();
    ui.label(egui::RichText::new(text).size(10.5).strong().color(p.dim));
}

/// Draw the 4 right-leaning slanted Aura spectrum stripes (BRAND.md §0).
pub fn draw_slanted_stripes(painter: &egui::Painter, rect: Rect) {
    let slant = (rect.height() * 0.42).min(rect.width() * 0.14);
    let gap = (rect.width() * 0.045).clamp(2.0, 5.0);
    let bar_w = ((rect.width() - slant - gap * 3.0) / 4.0).max(2.0);
    for (i, col) in SPECTRUM.iter().enumerate() {
        let x0 = rect.left() + i as f32 * (bar_w + gap);
        let poly = vec![
            Pos2::new(x0 + slant, rect.top()),
            Pos2::new(x0 + slant + bar_w, rect.top()),
            Pos2::new(x0 + bar_w, rect.bottom()),
            Pos2::new(x0, rect.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(poly, *col, Stroke::NONE));
    }
}

/// Draw a horizontal 4-segment hairline divider matching Aura Harness.
pub fn draw_hairline_stripes(ui: &mut egui::Ui, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(20.0), height), egui::Sense::hover());
    let step = rect.width() / 4.0;
    let painter = ui.painter();
    for (i, col) in SPECTRUM.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * step, rect.top()), Vec2::new(step, height));
        painter.rect_filled(r, Rounding::same(height * 0.4), col.gamma_multiply(0.85));
    }
}

/// Procedural Aura Circle orbital medallion (from aura_circle_logo.svg).
pub fn draw_aura_circle_emblem(painter: &egui::Painter, center: Pos2, radius: f32) {
    let p = palette();
    let disc_bg = if p.dark { Color32::from_rgb(14, 14, 17) } else { Color32::from_rgb(24, 23, 20) };
    painter.circle_filled(center, radius, disc_bg);
    painter.circle_stroke(center, radius - 0.8, Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(245, 239, 225, 58)));

    let outer_r = radius * 0.78;
    let stops = [p.teal, p.gold, p.coral, p.violet];
    for i in 0..36 {
        let ang = (i as f32 / 36.0) * TAU - std::f32::consts::FRAC_PI_2;
        let wave = 0.5 + 0.5 * (ang * 4.0).cos();
        let dot_r = (radius * (0.020 + 0.017 * wave)).max(1.0);
        let pos = Pos2::new(center.x + ang.cos() * outer_r, center.y + ang.sin() * outer_r);
        let seg = ((i * 4) / 36).min(3);
        let next = (seg + 1) % 4;
        let t = ((i as f32 / 36.0) * 4.0) - seg as f32;
        let col = lerp_color(stops[seg], stops[next], t).gamma_multiply(0.58 + 0.40 * wave);
        painter.circle_filled(pos, dot_r, col);
    }

    let track_r = radius * 0.56;
    let steps_per_quad = 14;
    for q in 0..4 {
        let a0 = (q as f32) * std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2;
        let a1 = a0 + std::f32::consts::FRAC_PI_2;
        let pts: Vec<Pos2> = (0..=steps_per_quad)
            .map(|k| {
                let a = a0 + (a1 - a0) * (k as f32 / steps_per_quad as f32);
                Pos2::new(center.x + a.cos() * track_r, center.y + a.sin() * track_r)
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new((radius * 0.055).max(1.8), stops[q])));
    }

    painter.circle_stroke(
        center,
        radius * 0.34,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 239, 225, 68)),
    );

    let cream = Color32::from_rgb(0xF4, 0xE6, 0xD0);
    for (q, col) in stops.iter().enumerate() {
        let ang = (q as f32) * std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_2;
        let pos = Pos2::new(center.x + ang.cos() * track_r, center.y + ang.sin() * track_r);
        let nr = (radius * 0.088).max(3.0);
        painter.circle_filled(pos, nr, disc_bg);
        painter.circle_stroke(pos, nr, Stroke::new((radius * 0.022).max(1.1), cream));
        painter.circle_filled(pos, nr * 0.46, *col);
    }

    painter.circle_filled(center, (radius * 0.062).max(2.2), cream);
    painter.circle_stroke(
        center,
        (radius * 0.125).max(4.5),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(244, 230, 208, 86)),
    );
}

/// Subtle architectural dot grid + whisper-quiet living Aura Circle halftone wave behind the canvas.
pub fn draw_studio_backdrop(painter: &egui::Painter, rect: Rect, phase: f32) {
    let p = palette();
    let step = 46.0_f32;
    let dot_col = if p.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        Color32::from_rgba_unmultiplied(29, 28, 20, 18)
    };
    let mut x = rect.left() + step * 0.5;
    while x < rect.right() {
        let mut y = rect.top() + step * 0.5;
        while y < rect.bottom() {
            painter.circle_filled(Pos2::new(x, y), 1.0, dot_col);
            y += step;
        }
        x += step;
    }

    let ribbon_colors = [p.teal, p.accent, p.gold, p.coral];
    let alpha_scale = if p.dark { 0.14 } else { 0.11 };
    let u_steps = 36;
    let v_steps = 8;
    for ui in 0..=u_steps {
        let u = ui as f32 / u_steps as f32;
        let sx = rect.left() + rect.width() * (-0.05 + u * 1.10);
        let sy = rect.bottom() - rect.height() * (0.06 + u * 0.86)
            + (u * 5.2 + phase).sin() * rect.height() * 0.07;
        let col_idx = ((u * 3.0) as usize).min(2);
        let frac = (u * 3.0) - col_idx as f32;
        let base_col = lerp_color(ribbon_colors[col_idx], ribbon_colors[col_idx + 1], frac);
        for vi in 0..=v_steps {
            let v = (vi as f32 / v_steps as f32) - 0.5;
            let px = sx + v * 32.0;
            let py = sy + v * 110.0 + (u * 7.0 + v * 2.5 - phase * 0.7).cos() * 14.0;
            if rect.contains(Pos2::new(px, py)) {
                let edge_fade = (1.0 - (v.abs() * 2.0)).clamp(0.15, 1.0);
                let dot_r = 1.4 + edge_fade * 1.9;
                painter.circle_filled(
                    Pos2::new(px, py),
                    dot_r,
                    base_col.gamma_multiply(alpha_scale * edge_fade),
                );
            }
        }
    }
}

/// Smoothly animated radial score ring (0..100) with glowing arc tip.
pub fn draw_score_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    score_anim: Option<f32>,
    subtitle: &str,
) {
    let p = palette();
    let track_col = if p.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        Color32::from_rgba_unmultiplied(29, 28, 20, 48)
    };
    let stroke_w = (radius * 0.13).clamp(4.0, 8.0);
    painter.circle_stroke(center, radius, Stroke::new(stroke_w, track_col));

    if let Some(sc_f) = score_anim {
        let sc = sc_f.round().clamp(0.0, 100.0) as u8;
        let frac = (sc_f / 100.0).clamp(0.02, 1.0);
        let col = score_color(sc);
        let segs = ((frac * 56.0).ceil() as usize).max(2);
        let a0 = -std::f32::consts::FRAC_PI_2;
        let pts: Vec<Pos2> = (0..=segs)
            .map(|i| {
                let a = a0 + TAU * frac * (i as f32 / segs as f32);
                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
            })
            .collect();
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(stroke_w, col)));
        if let Some(&tip) = pts.last() {
            painter.circle_filled(tip, stroke_w * 0.85, col.gamma_multiply(0.32));
            painter.circle_filled(tip, stroke_w * 0.45, col);
        }

        painter.text(
            Pos2::new(center.x, center.y - radius * 0.12),
            egui::Align2::CENTER_CENTER,
            format!("{sc}"),
            FontId::proportional((radius * 0.56).max(16.0)),
            p.text,
        );
        painter.text(
            Pos2::new(center.x, center.y + radius * 0.30),
            egui::Align2::CENTER_CENTER,
            subtitle,
            FontId::proportional((radius * 0.21).max(9.5)),
            col,
        );
    } else {
        painter.text(
            Pos2::new(center.x, center.y - radius * 0.08),
            egui::Align2::CENTER_CENTER,
            "--",
            FontId::proportional((radius * 0.52).max(15.0)),
            p.dim,
        );
        painter.text(
            Pos2::new(center.x, center.y + radius * 0.30),
            egui::Align2::CENTER_CENTER,
            subtitle,
            FontId::proportional((radius * 0.20).max(9.0)),
            p.dim,
        );
    }
}

pub fn score_color(score: u8) -> Color32 {
    let p = palette();
    if score >= 80 {
        p.teal
    } else if score >= 60 {
        p.gold
    } else {
        p.coral
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    Color32::from_rgb(r, g, bl)
}

pub fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GiB", b / GB)
    } else if b >= MB {
        format!("{:.1} MiB", b / MB)
    } else if b >= KB {
        format!("{:.0} KiB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
