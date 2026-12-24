//! Colours, taken from the wallpaper's palette and the settings.

use std::{env, fs};

use crate::config::{Colours, Role, Source};
use crate::paint::mix;

/// Red, green, blue.
pub type Rgb = [u8; 3];

/// Every colour the island uses. Drawing code never writes a colour itself, it takes one from here.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: Rgb,
    /// The hairline around the island.
    pub line: Rgb,
    /// The search field, and tiles of programs without an icon.
    pub field: Rgb,
    /// Main text.
    pub ink: Rgb,
    /// Side text.
    pub dim: Rgb,
    /// The one colour that stands out.
    pub accent: Rgb,
    /// Text on the accent.
    pub on_accent: Rgb,
    /// Something went wrong.
    pub alarm: Rgb,
    /// The marks for the microphone, a camera and the screen. They mean the same with every wallpaper.
    pub marks: [Rgb; 3],
}

/// "#rrggbb" to a colour. Longer ones ("#rrggbbaa") lose their end.
pub fn hex(text: &str) -> Option<Rgb> {
    let n = u32::from_str_radix(text.strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// From `a` (0) to `b` (1).
pub fn blend(a: Rgb, b: Rgb, amount: f64) -> Rgb {
    std::array::from_fn(|i| mix(a[i] as f64, b[i] as f64, amount.clamp(0.0, 1.0)).round() as u8)
}

/// How bright a colour is for the eye, 0 to 1 (WCAG 2).
fn brightness(c: Rgb) -> f64 {
    let channel = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// Contrast between two colours, 1 to 21 (WCAG 2). Text needs 4.5, shapes need 3.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (brightness(a), brightness(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better on `c`.
pub fn text_on(c: Rgb) -> Rgb {
    if contrast(c, [0; 3]) >= contrast(c, [255; 3]) { [0; 3] } else { [255; 3] }
}

/// `c`, moved towards black or white until it stands out enough from `background`.
fn readable(c: Rgb, background: Rgb, enough: f64) -> Rgb {
    let towards = text_on(background);
    (0..=20)
        .map(|i| blend(c, towards, i as f64 / 20.0))
        .find(|c| contrast(*c, background) >= enough)
        .unwrap_or(towards)
}

/// The file with the wallpaper's colours: the setting, `$ISLAND_PALETTE`, or the one Noctalia writes.
///
/// It is JSON: `{"dark": {"primary": "#93acbd", "secondary": …, "tertiary": …, "on_surface": …,
/// "on_surface_variant": …}}`. Any program that writes this can colour the island.
pub fn palette_file(colours: &Colours) -> String {
    let home = env::var("HOME").unwrap_or_default();
    if !colours.palette.is_empty() {
        return colours.palette.replacen('~', &home, 1);
    }
    env::var("ISLAND_PALETTE").unwrap_or_else(|_| format!("{home}/.config/noctalia/palettes/Wallpaper.json"))
}

impl Theme {
    pub fn load(colours: &Colours) -> Theme {
        let palette = match colours.source {
            Source::Wallpaper => fs::read_to_string(palette_file(colours)).unwrap_or_default(),
            Source::Fixed => String::new(),
        };
        Theme::make(colours, &palette)
    }

    /// `palette` may be empty or nonsense: what is missing comes from the settings.
    fn make(colours: &Colours, palette: &str) -> Theme {
        let palette: serde_json::Value = serde_json::from_str(palette).unwrap_or_default();
        let picture = |name: &str| palette["dark"][name].as_str().and_then(hex);
        let role = match colours.accent_from {
            Role::Primary => "primary",
            Role::Secondary => "secondary",
            Role::Tertiary => "tertiary",
        };
        let wanted = picture(role).or_else(|| hex(&colours.accent)).unwrap_or([210, 121, 44]);
        let background = blend(hex(&colours.background).unwrap_or([0; 3]), wanted, colours.background_tint);

        let light = text_on(background);
        let grey = |towards_background: f64| blend(light, background, towards_background);
        let text = |name: &str, plain: Rgb, enough: f64| {
            readable(blend(plain, picture(name).unwrap_or(plain), colours.grey_tint), background, enough)
        };
        let accent = readable(wanted, background, 3.0);
        Theme {
            background,
            line: grey(0.835),
            field: grey(0.91),
            ink: text("on_surface", grey(0.043), 7.0),
            dim: text("on_surface_variant", grey(0.36), 4.5),
            accent,
            on_accent: text_on(accent),
            alarm: readable([255, 106, 106], background, 4.5),
            marks: [[255, 159, 10], [48, 209, 88], [191, 90, 242]].map(|c| readable(c, background, 3.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colours() {
        assert_eq!(hex("#d2792c"), Some([210, 121, 44]));
        assert_eq!(hex("#d2792cff"), Some([210, 121, 44]));
        for bad in ["", "d2792c", "#d27", "#zzzzzz", "#ééé"] {
            assert_eq!(hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_wallpaper_gives_the_accent() {
        let palette = r##"{"dark": {"primary": "#93acbd", "secondary": "#547995"}}"##;
        let mut colours = Colours::default();
        assert_eq!(Theme::make(&colours, palette).accent, [147, 172, 189]);
        colours.accent_from = Role::Secondary;
        assert_eq!(Theme::make(&colours, palette).accent, [84, 121, 149]);
        assert_eq!(Theme::make(&colours, "nonsense").accent, [210, 121, 44]);
    }

    /// Whatever the wallpaper and the settings, everything can be read.
    #[test]
    fn everything_can_be_read_on_every_wallpaper() {
        for accent in ["#000000", "#ffffff", "#101060", "#ffff00", "#ff0000", "#7f7f7f"] {
            for background in ["#000000", "#ffffff", "#203040", "#808080"] {
                for tint in [0.0, 0.3, 1.0] {
                    let colours = Colours {
                        accent: accent.into(),
                        background: background.into(),
                        background_tint: tint,
                        source: Source::Fixed,
                        ..Default::default()
                    };
                    let t = Theme::make(&colours, "");
                    let case = format!("{accent} on {background}, tint {tint}: {t:?}");
                    assert!(contrast(t.dim, t.background) >= 4.4, "{case}");
                    assert!(contrast(t.accent, t.background) >= 3.0, "{case}");
                    assert!(contrast(t.on_accent, t.accent) >= 4.5, "{case}");
                }
            }
        }
    }
}
