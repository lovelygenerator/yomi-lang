//! The looks that come with the crate: colors and sizes by their roles (`Roles`), and the styles made from them (`Theme`).

use std::sync::LazyLock;

use yomi_sketch::gfx::{Color, Insets, Stroke};
use yomi_std::color::Space;

use crate::style::{PartState, Shadow, Style, StyleImage};

/// The colors that every role is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyColors {
    /// The surfaces, the text and the outlines.
    pub gray: Color,
    /// What stands out: the chosen part, the filled part of a gauge, the focus.
    pub accent: Color,
    /// What cannot be undone.
    pub danger: Color,
}

impl Default for KeyColors {
    fn default() -> KeyColors {
        KeyColors {
            gray: rgb255(0x6b, 0x70, 0x80),
            accent: rgb255(0x4c, 0x8d, 0xff),
            danger: rgb255(0xdc, 0x26, 0x26),
        }
    }
}

/// Light or dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scheme {
    /// Light text on dark surfaces.
    #[default]
    Dark,
    /// Dark text on light surfaces.
    Light,
}

/// The contrast of the text and the outlines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Contrast {
    /// Enough to read (4.5 for text by WCAG 2).
    #[default]
    Normal,
    /// More, for people who need it.
    High,
}

/// How much room the parts take: the paddings are 0.75, 1 or 1.25 times the normal ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Density {
    /// Less room.
    Compact,
    /// The normal room.
    #[default]
    Normal,
    /// More room.
    Comfortable,
}

/// What the roles are made for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mode {
    /// Light or dark.
    pub scheme: Scheme,
    /// The contrast.
    pub contrast: Contrast,
    /// The room of the parts.
    pub density: Density,
}

/// Colors and sizes by what they are for. `on_x` is the color of the text on `x`.
#[derive(Debug, Clone, PartialEq)]
pub struct Roles {
    /// The background of the screen (the kit does not draw it).
    pub surface: Color,
    /// Panels, popovers and toasts.
    pub surface_raised: Color,
    /// Buttons and the other parts that can be pressed.
    pub surface_control: Color,
    /// Text inputs and tooltips.
    pub surface_sunken: Color,
    /// Text.
    pub on_surface: Color,
    /// Less important text (placeholders).
    pub on_surface_muted: Color,
    /// Outlines that only divide.
    pub outline: Color,
    /// Outlines that show where a part is, and scroll bars.
    pub outline_strong: Color,
    /// What stands out: the chosen part, the filled part of a gauge.
    pub primary: Color,
    /// Text on `primary`.
    pub on_primary: Color,
    /// A soft background for a chosen tile.
    pub primary_soft: Color,
    /// What cannot be undone.
    pub danger: Color,
    /// Text on `danger`.
    pub on_danger: Color,
    /// The outline of the part that has the focus.
    pub focus: Color,
    /// Over the screen behind a dialog.
    pub scrim: Color,
    /// How much of the color of the text goes over a part under the pointer (0 to 1).
    pub hover: f64,
    /// How much a filled part darkens while pressed (0 to 1).
    pub pressed: f64,
    /// How much of the color of the text is left in a disabled part (0 to 1).
    pub disabled: f64,
    /// The padding of small things (above and below the text of a button).
    pub pad_small: f64,
    /// The padding of parts.
    pub pad: f64,
    /// The width of outlines.
    pub line: f64,
    /// The size of the text.
    pub text: f64,
    /// The size of titles.
    pub text_title: f64,
    /// The size of small text (tooltips).
    pub text_small: f64,
    /// The name of the font (`None`: the host's own).
    pub font: Option<String>,
}

/// Two roles whose colors are too close to read ([`Roles::issues`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastIssue {
    /// The role in front.
    pub front: &'static str,
    /// The role behind it.
    pub back: &'static str,
    /// The contrast ratio by WCAG 2 (1 to 21).
    pub ratio: f64,
    /// The ratio needed: 4.5 for text, 3 for outlines.
    pub need: f64,
}

impl Roles {
    /// The roles of a mode, made from tones of the key colors.
    pub fn new(keys: &KeyColors, mode: Mode) -> Roles {
        let g = |t| tone(keys.gray, t);
        let a = |t| tone(keys.accent, t);
        let d = |t| tone(keys.danger, t);
        let room = match mode.density {
            Density::Compact => 0.75,
            Density::Normal => 1.0,
            Density::Comfortable => 1.25,
        };
        let scrim = |a| Color { a, ..Color::BLACK };
        let dark = Roles {
            surface: g(20.0),
            surface_raised: g(25.0),
            surface_control: g(30.0),
            surface_sunken: g(15.0),
            on_surface: g(95.0),
            on_surface_muted: g(70.0),
            outline: g(35.0),
            outline_strong: g(50.0),
            primary: a(50.0),
            on_primary: g(100.0),
            primary_soft: a(35.0),
            danger: d(50.0),
            on_danger: g(100.0),
            focus: a(70.0),
            scrim: scrim(0.55),
            hover: 0.08,
            pressed: 0.2,
            disabled: 0.38,
            pad_small: 8.0 * room,
            pad: 16.0 * room,
            line: 2.0,
            text: crate::style::DEFAULT_TEXT_SIZE,
            text_title: 32.0,
            text_small: 16.0,
            font: None,
        };
        let light = || Roles {
            surface: g(98.0),
            surface_raised: g(100.0),
            surface_control: g(90.0),
            surface_sunken: g(100.0),
            on_surface: g(20.0),
            on_surface_muted: g(50.0),
            outline: g(85.0),
            outline_strong: g(60.0),
            primary_soft: a(90.0),
            focus: a(50.0),
            scrim: scrim(0.35),
            ..dark.clone()
        };
        match (mode.scheme, mode.contrast) {
            (Scheme::Dark, Contrast::Normal) => dark,
            (Scheme::Dark, Contrast::High) => Roles {
                on_surface: g(100.0),
                on_surface_muted: g(85.0),
                outline: g(50.0),
                outline_strong: g(70.0),
                primary: a(40.0),
                primary_soft: a(30.0),
                danger: d(40.0),
                focus: a(80.0),
                ..dark
            },
            (Scheme::Light, Contrast::Normal) => light(),
            (Scheme::Light, Contrast::High) => Roles {
                surface: g(100.0),
                on_surface: g(0.0),
                on_surface_muted: g(30.0),
                outline: g(60.0),
                outline_strong: g(40.0),
                primary: a(40.0),
                danger: d(40.0),
                focus: a(30.0),
                ..light()
            },
        }
    }

    /// The roles with every size multiplied by `k`.
    pub fn scaled(mut self, k: f64) -> Roles {
        for size in [
            &mut self.pad_small,
            &mut self.pad,
            &mut self.line,
            &mut self.text,
            &mut self.text_title,
            &mut self.text_small,
        ] {
            *size *= k;
        }
        self
    }

    /// The pairs of roles whose colors are too close: text on each surface, and the outlines of the focus and of the text
    /// inputs on `surface`.
    pub fn issues(&self) -> Vec<ContrastIssue> {
        let pairs = [
            ("on_surface", self.on_surface, "surface", self.surface, 4.5),
            (
                "on_surface",
                self.on_surface,
                "surface_raised",
                self.surface_raised,
                4.5,
            ),
            (
                "on_surface",
                self.on_surface,
                "surface_control",
                self.surface_control,
                4.5,
            ),
            (
                "on_surface",
                self.on_surface,
                "surface_sunken",
                self.surface_sunken,
                4.5,
            ),
            (
                "on_surface",
                self.on_surface,
                "primary_soft",
                self.primary_soft,
                4.5,
            ),
            (
                "on_surface_muted",
                self.on_surface_muted,
                "surface",
                self.surface,
                4.5,
            ),
            (
                "on_surface_muted",
                self.on_surface_muted,
                "surface_raised",
                self.surface_raised,
                4.5,
            ),
            (
                "on_surface_muted",
                self.on_surface_muted,
                "surface_sunken",
                self.surface_sunken,
                4.5,
            ),
            ("on_primary", self.on_primary, "primary", self.primary, 4.5),
            ("on_danger", self.on_danger, "danger", self.danger, 4.5),
            ("focus", self.focus, "surface", self.surface, 3.0),
            (
                "outline_strong",
                self.outline_strong,
                "surface",
                self.surface,
                3.0,
            ),
        ];
        let close = pairs.into_iter().filter_map(|(front, a, back, b, need)| {
            let ratio = contrast(a, b);
            (ratio < need).then_some(ContrastIssue {
                front,
                back,
                ratio,
                need,
            })
        });
        close.collect()
    }
}

/// The contrast ratio of two colors by WCAG 2 (1 to 21). The opacity is not counted.
pub fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The key color mixed toward black or white in Oklab, up to the lightness `t` (0 to 100).
fn tone(key: Color, t: f64) -> Color {
    let (k, x) = (lightness(key), t / 100.0);
    let (to, share) = if x <= k {
        (Color::BLACK, if k > 0.0 { 1.0 - x / k } else { 0.0 })
    } else {
        (Color::WHITE, (x - k) / (1.0 - k))
    };
    key.mix(to, share, Space::Oklab)
}

/// The lightness in Oklab (0 to 1).
fn lightness(c: Color) -> f64 {
    let linear = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s
}

fn rgb255(r: u8, g: u8, b: u8) -> Color {
    let share = |v: u8| f64::from(v) / 255.0;
    Color::rgb(share(r), share(g), share(b))
}

/// A set of looks, one for each part. What a host does not give with [`UiHost::style`](crate::UiHost::style) comes from the
/// theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    roles: Roles,
    /// Double outlines around windows and a mark at the part that has the focus.
    frame: bool,
    /// The images of the backgrounds: the start of their names, and the nine-slice borders.
    images: Option<(String, Insets)>,
}

static DARK: LazyLock<Theme> =
    LazyLock::new(|| Theme::from_roles(Roles::new(&KeyColors::default(), Mode::default())));
static LIGHT: LazyLock<Theme> = LazyLock::new(|| {
    let mode = Mode {
        scheme: Scheme::Light,
        ..Mode::default()
    };
    Theme::from_roles(Roles::new(&KeyColors::default(), mode))
});

impl Default for Theme {
    fn default() -> Theme {
        Theme::dark()
    }
}

impl Theme {
    /// Light text on dark surfaces.
    pub fn dark() -> Theme {
        DARK.clone()
    }

    /// Dark text on light surfaces.
    pub fn light() -> Theme {
        LIGHT.clone()
    }

    /// `dark` with the windows of old games: double outlines, and `▶` at the button that has the focus.
    pub fn framed() -> Theme {
        Theme::dark().with_frame()
    }

    /// The theme that comes with the crate for a name of `ui::theme`: `"dark"`, `"light"` or `"framed"`.
    pub fn named(name: &str) -> Option<Theme> {
        match name {
            "dark" => Some(Theme::dark()),
            "light" => Some(Theme::light()),
            "framed" => Some(Theme::framed()),
            _ => None,
        }
    }

    /// The theme made from roles: every color and size of the looks comes from a role.
    pub fn from_roles(roles: Roles) -> Theme {
        Theme {
            roles,
            frame: false,
            images: None,
        }
    }

    /// The theme with double outlines around the windows, and `▶` at the button that has the focus.
    pub fn with_frame(self) -> Theme {
        Theme {
            frame: true,
            ..self
        }
    }

    /// The theme with nine-sliced images for the backgrounds of `button`, `icon_button`, `picker`, `dropdown`, `tab`,
    /// `option`, `day`, `panel`, `popover` and `text_input`. Their names are `prefix`, the part, the state and `.png`:
    /// `"{prefix}button_normal.png"`, `_selected`, `_hovered`, `_focused`, `_pressed`, `_disabled`; and
    /// `"{prefix}panel.png"` and `"{prefix}popover.png"` without a state.
    pub fn with_images(self, prefix: &str, slice: Insets) -> Theme {
        Theme {
            images: Some((prefix.to_string(), slice)),
            ..self
        }
    }

    /// The theme with every size multiplied by `k` (the texts, the paddings and the outlines, not the borders of the images).
    pub fn scaled(self, k: f64) -> Theme {
        Theme {
            roles: self.roles.scaled(k),
            ..self
        }
    }

    /// What the looks are made from.
    pub fn roles(&self) -> &Roles {
        &self.roles
    }

    /// The look of the style `name` in a state, or `None` for a name that is neither of a part nor `primary` or `danger`.
    pub fn style(&self, name: &str, state: PartState) -> Option<Style> {
        let r = &self.roles;
        let mut style = match name {
            "button" | "picker" | "dropdown" | "date_picker" | "color_picker" | "tab" => {
                self.button(state)
            }
            "primary" => self.filled(state, r.primary, r.on_primary),
            "danger" => self.filled(state, r.danger, r.on_danger),
            "icon_button" => Style {
                padding: Some(all(r.pad_small)),
                ..self.button(state)
            },
            "option" | "radio" => Style {
                fill: self.button(state).fill.filter(|_| {
                    let chosen = state == PartState::Selected && name == "option";
                    chosen || matches!(state, PartState::Hovered | PartState::Pressed)
                }),
                text_color: match state {
                    PartState::Selected if name == "radio" => Some(r.on_surface),
                    _ => self.button(state).text_color,
                },
                padding: Some(sides(r.pad_small, r.pad_small / 2.0)),
                ..self.button(state)
            },
            "day" | "swatch" => Style {
                fill: match state {
                    PartState::Normal | PartState::Disabled => None,
                    PartState::Selected => Some(r.primary_soft),
                    _ => self.button(state).fill,
                },
                stroke: match state {
                    PartState::Selected => Some(Stroke::new(r.primary, r.line)),
                    _ => self.button(state).stroke,
                },
                text_color: match state {
                    PartState::Selected => Some(r.on_surface),
                    _ => self.button(state).text_color,
                },
                padding: Some(all(r.pad_small / 2.0)),
                ..Style::default()
            },
            "panel" => Style {
                fill: Some(r.surface_raised),
                text_color: Some(r.on_surface),
                padding: Some(all(r.pad)),
                ..Style::default()
            },
            "popover" => Style {
                fill: Some(r.surface_raised),
                stroke: Some(Stroke::new(r.outline, r.line)),
                text_color: Some(r.on_surface),
                padding: Some(all(r.pad_small)),
                shadow: Some(Shadow {
                    x: 0.0,
                    y: r.line * 2.0,
                    color: Color {
                        a: 0.35,
                        ..Color::BLACK
                    },
                }),
                ..Style::default()
            },
            "toast" => Style {
                fill: Some(r.surface_raised),
                stroke: Some(Stroke::new(r.primary, r.line)),
                text_color: Some(r.on_surface),
                padding: Some(sides(r.pad, r.pad_small)),
                ..Style::default()
            },
            "tooltip" => Style {
                fill: Some(r.surface_sunken),
                stroke: Some(Stroke::new(r.outline, r.line / 2.0)),
                text_color: Some(r.on_surface),
                text_size: Some(r.text_small),
                padding: Some(sides(r.pad_small, r.pad_small / 2.0)),
                ..Style::default()
            },
            "text_input" | "text_area" => self.field(state),
            // Also seen on a button in any state, whose colors it does not take
            "gauge" => Style {
                accent: Some(match state {
                    PartState::Disabled => self.disabled_text(),
                    _ => r.focus,
                }),
                fill: Some(r.surface_sunken),
                stroke: Some(Stroke::new(r.outline, r.line / 2.0)),
                ..Style::default()
            },
            "check" | "slider" => Style {
                accent: Some(match state {
                    PartState::Disabled => self.disabled_text(),
                    _ => r.focus,
                }),
                padding: None,
                fill: match state {
                    PartState::Pressed => self.button(PartState::Hovered).fill,
                    _ => self.button(state).fill,
                },
                stroke: self.button(state).stroke,
                text_color: match state {
                    PartState::Disabled => Some(self.disabled_text()),
                    _ => None,
                },
                ..Style::default()
            },
            "link" => {
                let (color, width) = match state {
                    PartState::Selected => (r.primary, r.line * 2.0),
                    _ => (r.outline_strong, r.line),
                };
                Style {
                    stroke: Some(Stroke::new(color, width)),
                    text_color: Some(r.on_surface),
                    text_size: Some(r.text_small),
                    ..Style::default()
                }
            }
            "scroll" => Style {
                accent: Some(r.outline_strong),
                ..Style::default()
            },
            // No outline for the focus of a canvas, which it has without anyone asking for it
            "area" | "canvas" => Style {
                stroke: self.focus(state).filter(|_| name == "area").or_else(|| {
                    (state == PartState::Selected).then(|| Stroke::new(r.primary, r.line))
                }),
                ..Style::default()
            },
            "dialog" => Style {
                fill: Some(r.scrim),
                ..Style::default()
            },
            "title" => Style {
                text_size: Some(r.text_title),
                ..Style::default()
            },
            "row" | "column" | "grid" | "stack" | "spacer" | "text" | "image" | "pan" | "graph" => {
                Style::default()
            }
            _ => return None,
        };
        if self.frame {
            self.add_frame(name, state, &mut style);
        }
        if let Some((prefix, slice)) = &self.images {
            let image = match name {
                "panel" | "popover" => Some(format!("{prefix}{name}.png")),
                "button" | "icon_button" | "picker" | "dropdown" | "tab" | "option" | "day"
                | "text_input" => Some(format!("{prefix}{name}_{}.png", state.name())),
                _ => None,
            };
            if let Some(name) = image {
                style.image = Some(StyleImage {
                    name,
                    slice: Some(*slice),
                    tint: Color::WHITE,
                });
                (style.fill, style.stroke, style.inner) = (None, None, None);
            }
        }
        Some(style)
    }

    /// The size and the font of the text where no part gives them.
    pub(crate) fn text(&self) -> (f64, Option<String>) {
        (self.roles.text, self.roles.font.clone())
    }

    /// The color of the text outside of any panel.
    pub(crate) fn text_color(&self) -> Color {
        self.roles.on_surface
    }

    /// The color of the placeholder of a text input.
    pub(crate) fn muted(&self) -> Color {
        self.roles.on_surface_muted
    }

    fn focus(&self, state: PartState) -> Option<Stroke> {
        (state == PartState::Focused).then(|| Stroke::new(self.roles.focus, self.roles.line))
    }

    fn disabled_text(&self) -> Color {
        let r = &self.roles;
        mix(r.surface, r.on_surface, r.disabled)
    }

    fn button(&self, state: PartState) -> Style {
        let r = &self.roles;
        let (fill, text) = match state {
            PartState::Normal => (r.surface_control, r.on_surface),
            PartState::Hovered | PartState::Focused => {
                (mix(r.surface_control, r.on_surface, r.hover), r.on_surface)
            }
            PartState::Selected => (r.primary, r.on_primary),
            PartState::Pressed => (mix(r.primary, Color::BLACK, r.pressed), r.on_primary),
            PartState::Disabled => (mix(r.surface_control, r.surface, 0.5), self.disabled_text()),
        };
        Style {
            fill: Some(fill),
            stroke: self.focus(state),
            text_color: Some(text),
            padding: Some(sides(r.pad, r.pad_small)),
            ..Style::default()
        }
    }

    fn filled(&self, state: PartState, color: Color, on: Color) -> Style {
        let fill = match state {
            PartState::Disabled => return self.button(state),
            PartState::Hovered | PartState::Focused => mix(color, on, 0.12),
            PartState::Pressed => mix(color, Color::BLACK, self.roles.pressed),
            _ => color,
        };
        Style {
            fill: Some(fill),
            text_color: Some(on),
            ..self.button(state)
        }
    }

    fn field(&self, state: PartState) -> Style {
        let r = &self.roles;
        let border = match state {
            PartState::Focused | PartState::Pressed => r.focus,
            PartState::Hovered => r.outline_strong,
            _ => r.outline,
        };
        let disabled = state == PartState::Disabled;
        Style {
            fill: Some(r.surface_sunken),
            stroke: Some(Stroke::new(border, r.line)),
            accent: Some(r.on_surface),
            text_color: Some(if disabled {
                self.disabled_text()
            } else {
                r.on_surface
            }),
            padding: Some(sides(r.pad_small, r.pad_small)),
            ..Style::default()
        }
    }

    fn add_frame(&self, name: &str, state: PartState, style: &mut Style) {
        let r = &self.roles;
        match name {
            "panel" | "popover" | "toast" => {
                style.stroke = Some(Stroke::new(r.on_surface, r.line));
                style.inner = Some(Stroke::new(r.outline_strong, r.line / 2.0));
            }
            "button" | "primary" | "danger" | "picker" | "dropdown" | "tab" | "option" => {
                // The room for the mark is there in every state, so nothing moves when the focus does
                let padding = style.padding.get_or_insert(all(0.0));
                padding.left += r.text * 0.75;
                style.stroke = None;
                if matches!(state, PartState::Focused | PartState::Hovered) {
                    style.cursor = Some("▶".into());
                }
            }
            _ => {}
        }
    }
}

fn mix(a: Color, b: Color, x: f64) -> Color {
    a.mix(b, x, Space::Srgb)
}

fn all(v: f64) -> Insets {
    sides(v, v)
}

fn sides(x: f64, y: f64) -> Insets {
    Insets {
        left: x,
        top: y,
        right: x,
        bottom: y,
    }
}
