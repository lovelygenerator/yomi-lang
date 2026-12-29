//! What the host gives to lay out and draw a tree: the size of text and images, and the looks behind the style names.

use yomi_sketch::gfx::{Color, Insets, Size, Stroke, TextQuery, estimate_text_size};

use crate::theme::Theme;

/// What a person is doing with a part. Of the states that apply, the last in this list is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PartState {
    /// Nothing.
    Normal,
    /// It is the one chosen (`ui::selected`). Under the pointer it stays this; with the focus it is this with the outline of
    /// `Focused`.
    Selected,
    /// The pointer is over it.
    Hovered,
    /// It has the focus.
    Focused,
    /// It is being pressed.
    Pressed,
    /// It does not answer the input.
    Disabled,
}

impl PartState {
    /// The name in lower case (`"hovered"`), as in the names of the images of [`Theme::with_images`].
    pub fn name(self) -> &'static str {
        match self {
            PartState::Normal => "normal",
            PartState::Selected => "selected",
            PartState::Hovered => "hovered",
            PartState::Focused => "focused",
            PartState::Pressed => "pressed",
            PartState::Disabled => "disabled",
        }
    }
}

/// The look of a part. `None` leaves something out, except for the text, which takes it from the part around it.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct Style {
    /// The color of the background (of a slider, the bar).
    pub fill: Option<Color>,
    /// The outline of the background.
    pub stroke: Option<Stroke>,
    /// A second outline a little inside the background.
    pub inner: Option<Stroke>,
    /// A shape of the size of the part, behind the background.
    pub shadow: Option<Shadow>,
    /// The image of the background, drawn over the color.
    pub image: Option<StyleImage>,
    /// The color of what shows a value: the filled part of a gauge, the mark of a check, the knob of a slider, the
    /// caret of a text input, the bar of a scroll.
    pub accent: Option<Color>,
    /// The color of the text.
    pub text_color: Option<Color>,
    /// The size of the letters.
    pub text_size: Option<f64>,
    /// The name of the font, which goes into the measuring and the shapes.
    pub font: Option<String>,
    /// The space between the edge and the children, for a part without `.padding`.
    pub padding: Option<Insets>,
    /// A text drawn at the left edge, inside the padding (a mark at the part that has the focus).
    pub cursor: Option<String>,
}

/// The shadow of a part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    /// How far it is to the right.
    pub x: f64,
    /// How far it is down.
    pub y: f64,
    /// Its color.
    pub color: Color,
}

/// The image of a background, stretched over the part.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleImage {
    /// The name of the image.
    pub name: String,
    /// The nine-slice borders in image pixels.
    pub slice: Option<Insets>,
    /// Multiplied with the colors of the image.
    pub tint: Color,
}

/// What the host tells `layout` and `Laid::shapes`. Every method has a default, so `impl UiHost for MyHost {}` works.
pub trait UiHost {
    /// The size of the box of a text, measured with the font that it is drawn with. By default an estimate from the number
    /// of the letters.
    fn measure(&self, query: &TextQuery<'_>) -> Size {
        estimate_text_size(query)
    }

    /// The size of an image in its pixels, or `None` when it is not known (then a part without a size takes no room).
    fn image_size(&self, _name: &str) -> Option<Size> {
        None
    }

    /// The look of the style `name` in a state. `name` is what `.style` gave, or the name of the function that made the part
    /// (`"button"`, `"panel"`). `None` for the look of the [theme](UiHost::theme). The padding, the size of the text and the font are
    /// read in the state `Normal` for the layout, so they must be the same in every state.
    fn style(&self, _name: &str, _state: PartState) -> Option<Style> {
        None
    }

    /// The theme of the name given to `ui::theme` (`None`: not given yet). By default those of [`Theme::named`], and the dark
    /// one for no name and for names that nobody knows.
    fn theme(&self, name: Option<&str>) -> Theme {
        name.and_then(Theme::named).unwrap_or_default()
    }

    /// The seconds in which a part goes from the look of one state to that of another (0: at once). By default 0.12.
    fn motion(&self) -> f64 {
        0.12
    }
}

/// A host with only the defaults.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlainHost;

impl UiHost for PlainHost {}

/// The size of the letters in the themes of the crate.
pub const DEFAULT_TEXT_SIZE: f64 = 24.0;
