//! Shared product/POC palette and geometry, sourced from docs/design/DESIGN_SYSTEM.md.
use gpui_kit::{
    App, WindowAppearance,
    component::{Theme, ThemeMode},
    px, rgb,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AppearanceChoice {
    Light,
    Dark,
    #[default]
    System,
}

impl AppearanceChoice {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Light => "Clair",
            Self::Dark => "Sombre",
            Self::System => "Système",
        }
    }
    pub(crate) fn mode(self, appearance: WindowAppearance) -> ThemeMode {
        match self {
            Self::Light => ThemeMode::Light,
            Self::Dark => ThemeMode::Dark,
            Self::System => appearance.into(),
        }
    }

    pub(crate) fn apply(self, cx: &mut App) {
        let mode = self.mode(cx.window_appearance());
        Theme::change(mode, None, cx);
        let palette = Palette::for_mode(mode);
        Theme::update(cx, |theme| {
            theme.font_family = "Segoe UI".into();
            theme.font_size = px(14.);
            theme.radius = px(6.);
            theme.colors.background = rgb(palette.background).into();
            theme.colors.foreground = rgb(palette.foreground).into();
            theme.colors.muted_foreground = rgb(palette.secondary_text).into();
            theme.colors.border = rgb(palette.border).into();
            theme.colors.button = rgb(palette.surface).into();
            theme.colors.button_foreground = rgb(palette.foreground).into();
            theme.colors.button_hover = rgb(palette.raised).into();
            theme.colors.button_active = rgb(palette.selection).into();
            theme.colors.accent = rgb(palette.selection).into();
            theme.colors.accent_foreground = rgb(palette.selection_text).into();
            theme.colors.primary = rgb(palette.primary).into();
            theme.colors.primary_foreground = rgb(0xffffff).into();
            theme.colors.ring = rgb(palette.focus).into();
            theme.colors.sidebar = rgb(palette.sidebar).into();
            theme.colors.sidebar_foreground = rgb(palette.foreground).into();
            theme.colors.sidebar_border = rgb(palette.border).into();
            theme.colors.sidebar_accent = rgb(palette.selection).into();
            theme.colors.sidebar_accent_foreground = rgb(palette.selection_text).into();
            theme.colors.group_box = rgb(palette.surface).into();
            theme.colors.group_box_foreground = rgb(palette.foreground).into();
            theme.colors.table = rgb(palette.surface).into();
            theme.colors.table_head = rgb(palette.raised).into();
            theme.colors.input = rgb(palette.surface).into();
        });
    }
}

struct Palette {
    sidebar: u32,
    background: u32,
    foreground: u32,
    secondary_text: u32,
    surface: u32,
    raised: u32,
    border: u32,
    selection: u32,
    selection_text: u32,
    primary: u32,
    focus: u32,
}

impl Palette {
    fn for_mode(mode: ThemeMode) -> Self {
        if mode.is_dark() {
            Self {
                sidebar: 0x1b1f27,
                background: 0x14171d,
                foreground: 0xe5e7eb,
                secondary_text: 0x9da8ba,
                surface: 0x20252f,
                raised: 0x252b36,
                border: 0x323946,
                selection: 0x303e58,
                selection_text: 0xc3d7ff,
                // Reference #4879D7 with white text is only 4.21:1; this AA adjustment is documented.
                primary: 0x3f6cc4,
                focus: 0x93b7ff,
            }
        } else {
            Self {
                sidebar: 0xe9edf3,
                background: 0xf5f7fa,
                foreground: 0x202938,
                secondary_text: 0x526176,
                surface: 0xffffff,
                raised: 0xf0f3f8,
                border: 0xd1d8e3,
                selection: 0xdce7fc,
                selection_text: 0x244c9a,
                primary: 0x315fbd,
                focus: 0x315fbd,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: u32) -> f64 {
        [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
            .into_iter()
            .map(|(shift, weight)| {
                let channel = f64::from((color >> shift) & 255) / 255.;
                weight
                    * if channel <= 0.04045 {
                        channel / 12.92
                    } else {
                        ((channel + 0.055) / 1.055).powf(2.4)
                    }
            })
            .sum()
    }
    fn contrast(first: u32, second: u32) -> f64 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn text_pairs_meet_aa_in_both_palettes() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let p = Palette::for_mode(mode);
            for (foreground, background) in [
                (p.foreground, p.background),
                (p.foreground, p.surface),
                (p.foreground, p.raised),
                (p.secondary_text, p.background),
                (p.selection_text, p.selection),
                (0xffffff, p.primary),
            ] {
                assert!(
                    contrast(foreground, background) >= 4.5,
                    "Text contrast: {mode:?}"
                );
            }
            assert!(contrast(p.focus, p.surface) >= 3.);
            assert!(contrast(p.focus, p.background) >= 3.);
        }
    }

    #[test]
    fn system_choice_tracks_appearance_while_explicit_choices_ignore_it() {
        assert!(
            AppearanceChoice::System
                .mode(WindowAppearance::Dark)
                .is_dark()
        );
        assert!(
            !AppearanceChoice::System
                .mode(WindowAppearance::Light)
                .is_dark()
        );
        assert!(
            !AppearanceChoice::Light
                .mode(WindowAppearance::Dark)
                .is_dark()
        );
        assert!(
            AppearanceChoice::Dark
                .mode(WindowAppearance::Light)
                .is_dark()
        );
        assert!(contrast(0xffffff, 0x4879d7) < 4.5);
    }
}
