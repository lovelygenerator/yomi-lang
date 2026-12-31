//! The `image` package: instructions for components that show images such as characters, backgrounds and icons
//! (`spec/packages/image.md`).
//!
//! Images are placed in named slots (`slot`). Drawing is the host's job. Commands only change the state ([`ImageState`])
//! and add one-time events as cues ([`ImageCue`]). `items` is the state for redrawing after a load or rollback, and `cues`
//! holds only those added after the last `resume` (emptied at the start of the next `run` / `resume` and right after
//! loading or restoring).
//!
//! The stacking order is by the stacking value (`layer`; smaller is further back), and for equal values, the order the
//! slots were added (later ones in front).

use serde::{Deserialize, Serialize};
use yomi_core::{CommandError, Ctx, MigrateError, Package, PackageReg, Value, decode_slice};

use crate::check::{finite, non_negative, positive, unit_range};

/// The `image` package. It has no persistent slice.
pub struct Image;

/// One image being shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The name of the slot.
    pub slot: String,
    /// The name of the asset (the host maps it to an asset).
    pub name: String,
    /// The x position (in a coordinate system decided by the host).
    pub x: f64,
    /// The y position (in a coordinate system decided by the host).
    pub y: f64,
    /// The stacking value (smaller is further back; default 0).
    pub layer: i64,
    /// The scale (greater than 0; default 1.0).
    pub scale: f64,
    /// Whether it is flipped horizontally (default `false`).
    pub flip: bool,
    /// Opacity (0.0 to 1.0; default 1.0).
    pub alpha: f64,
}

impl Item {
    /// An image placed in a slot for the first time (transforms have default values).
    fn new(slot: String, name: String, x: f64, y: f64) -> Self {
        Self {
            slot,
            name,
            x,
            y,
            layer: 0,
            scale: 1.0,
            flip: false,
            alpha: 1.0,
        }
    }
}

/// A one-time image event. Each cue carries the values right after the command ran, so several cues for one slot at the same
/// stop point can be drawn in order (`items` holds only the last values).
///
/// The cues of version 1 are the first 4. New variants are added at the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ImageCue {
    /// An image was placed in a slot (appears over `fade` seconds). The values are those of the image in the slot after it
    /// was placed (a replaced image keeps its stacking value and transforms).
    Show {
        /// The name of the slot.
        slot: String,
        /// The name of the asset.
        name: String,
        /// The x position.
        x: f64,
        /// The y position.
        y: f64,
        /// The stacking value.
        layer: i64,
        /// The scale.
        scale: f64,
        /// Whether it is flipped horizontally.
        flip: bool,
        /// Opacity.
        alpha: f64,
        /// Fade duration in seconds (0 or more).
        fade: f64,
    },
    /// The image in a slot was moved to (`x`, `y`) (over `seconds` seconds).
    Move {
        /// The name of the slot.
        slot: String,
        /// The x position after the move.
        x: f64,
        /// The y position after the move.
        y: f64,
        /// Movement duration in seconds (0 or more).
        seconds: f64,
    },
    /// The image in a slot was removed (disappears over `fade` seconds).
    Hide {
        /// The name of the slot.
        slot: String,
        /// Fade duration in seconds (0 or more).
        fade: f64,
    },
    /// All slots were emptied (disappear over `fade` seconds).
    Clear {
        /// Fade duration in seconds (0 or more).
        fade: f64,
    },
    /// The stacking value of a slot was changed (immediately).
    Layer {
        /// The name of the slot.
        slot: String,
        /// The stacking value after the change.
        layer: i64,
    },
    /// The scale of the image in a slot was changed (over `seconds` seconds).
    Scale {
        /// The name of the slot.
        slot: String,
        /// The scale after the change.
        scale: f64,
        /// Duration of the change in seconds (0 or more).
        seconds: f64,
    },
    /// Whether the image in a slot is flipped horizontally was changed (immediately).
    Flip {
        /// The name of the slot.
        slot: String,
        /// Whether it is flipped after the change.
        flip: bool,
    },
    /// The opacity of the image in a slot was changed (over `seconds` seconds).
    Alpha {
        /// The name of the slot.
        slot: String,
        /// The opacity after the change.
        alpha: f64,
        /// Duration of the change in seconds (0 or more).
        seconds: f64,
    },
}

/// The cues of versions 1 and 2 (no values). Used only to read saves of older versions; their cues are dropped.
#[derive(Serialize, Deserialize)]
enum OldImageCue {
    Show { slot: String, fade: f64 },
    Move { slot: String, seconds: f64 },
    Hide { slot: String, fade: f64 },
    Clear { fade: f64 },
    Layer { slot: String },
    Scale { slot: String, seconds: f64 },
    Flip { slot: String },
    Alpha { slot: String, seconds: f64 },
}

/// An image of version 1 (no transforms). Used only when reading saves of an older version.
#[derive(Serialize, Deserialize)]
struct ItemV1 {
    slot: String,
    name: String,
    x: f64,
    y: f64,
}

/// The state slice of version 1.
#[derive(Serialize, Deserialize)]
struct ImageStateV1 {
    items: Vec<ItemV1>,
    cues: Vec<OldImageCue>,
}

/// The state slice of version 2.
#[derive(Serialize, Deserialize)]
struct ImageStateV2 {
    items: Vec<Item>,
    cues: Vec<OldImageCue>,
}

/// The state slice of version 3 (the cues were in the state).
#[derive(Serialize, Deserialize)]
struct ImageStateV3 {
    items: Vec<Item>,
    cues: Vec<ImageCue>,
}

/// The warning when a slot is empty (not an error: it depends on the way the script came here, and nothing needs undoing).
fn warn_empty(ctx: &mut Ctx<Image>, command: &'static str, slot: String) {
    ctx.warn(
        "image.slot_empty",
        [("command", command.into()), ("slot", slot.into())],
    );
}

/// The state slice of `image`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageState {
    /// What is being shown (in the order the slots were added). The drawing order is by `layer`, smallest first, and for
    /// equal values, this order (later ones in front).
    pub items: Vec<Item>,
}

impl Package for Image {
    const NAME: &'static str = "image";
    const NAMESPACE: Option<&'static str> = Some("present");
    /// Version 2 added the stacking value and transforms (`layer`, `scale`, `flip`, `alpha`) to `Item`. Version 3 added the
    /// values to the cues.
    const VERSION: u32 = 4;
    type State = ImageState;
    type Persistent = ();
    type Cues = Vec<ImageCue>;

    fn migrate(old_version: u32, raw: &[u8]) -> Result<ImageState, MigrateError> {
        match old_version {
            1 => {
                let old: ImageStateV1 = decode_slice(raw)?;
                Ok(ImageState {
                    items: old
                        .items
                        .into_iter()
                        .map(|i| Item::new(i.slot, i.name, i.x, i.y))
                        .collect(),
                })
            }
            2 => {
                let old: ImageStateV2 = decode_slice(raw)?;
                Ok(ImageState { items: old.items })
            }
            3 => {
                let old: ImageStateV3 = decode_slice(raw)?;
                Ok(ImageState { items: old.items })
            }
            v => Err(MigrateError::unsupported_version(v)),
        }
    }

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect(
            "image::show",
            |ctx: &mut Ctx<Image>, slot: String, name: String, x: f64, y: f64, fade: f64| {
                finite("image::show", "x", x)?;
                finite("image::show", "y", y)?;
                non_negative("image::show", "fade", fade)?;
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                // If the slot already has one, replace the image and position (the stacking order and transforms do not change)
                let item = match s.items.iter().position(|i| i.slot == slot) {
                    Some(at) => {
                        let item = &mut s.items[at];
                        item.name = name;
                        item.x = x;
                        item.y = y;
                        item.clone()
                    }
                    None => {
                        let item = Item::new(slot, name, x, y);
                        s.items.push(item.clone());
                        item
                    }
                };
                cues.push(ImageCue::Show {
                    slot: item.slot,
                    name: item.name,
                    x: item.x,
                    y: item.y,
                    layer: item.layer,
                    scale: item.scale,
                    flip: item.flip,
                    alpha: item.alpha,
                    fade,
                });
                Ok::<(), CommandError>(())
            },
        )
        .param_names(&["slot", "name", "x", "y", "fade"])
        .defaults(&[
            ("x", Value::Float(0.0)),
            ("y", Value::Float(0.0)),
            ("fade", Value::Float(0.0)),
        ]);
        reg.effect(
            "image::move",
            |ctx: &mut Ctx<Image>, slot: String, x: f64, y: f64, seconds: f64| {
                finite("image::move", "x", x)?;
                finite("image::move", "y", y)?;
                non_negative("image::move", "seconds", seconds)?;
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                let Some(item) = s.items.iter_mut().find(|i| i.slot == slot) else {
                    warn_empty(ctx, "image::move", slot);
                    return Ok::<(), CommandError>(());
                };
                item.x = x;
                item.y = y;
                cues.push(ImageCue::Move {
                    slot,
                    x,
                    y,
                    seconds,
                });
                Ok(())
            },
        )
        .param_names(&["slot", "x", "y", "seconds"])
        .defaults(&[("seconds", Value::Float(0.0))]);
        reg.effect(
            "image::hide",
            |ctx: &mut Ctx<Image>, slot: String, fade: f64| {
                non_negative("image::hide", "fade", fade)?;
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                // If the slot is empty, do nothing
                if let Some(i) = s.items.iter().position(|i| i.slot == slot) {
                    s.items.remove(i);
                    cues.push(ImageCue::Hide { slot, fade });
                }
                Ok::<(), CommandError>(())
            },
        )
        .param_names(&["slot", "fade"])
        .defaults(&[("fade", Value::Float(0.0))]);
        reg.effect("image::clear", |ctx: &mut Ctx<Image>, fade: f64| {
            non_negative("image::clear", "fade", fade)?;
            let (s, cues) = ctx.state_and_cues_mut();
            // If already empty, do nothing
            if !s.items.is_empty() {
                s.items.clear();
                cues.push(ImageCue::Clear { fade });
            }
            Ok::<(), CommandError>(())
        })
        .param_names(&["fade"])
        .defaults(&[("fade", Value::Float(0.0))]);
        reg.effect(
            "image::layer",
            |ctx: &mut Ctx<Image>, slot: String, layer: i64| {
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                let Some(item) = s.items.iter_mut().find(|i| i.slot == slot) else {
                    warn_empty(ctx, "image::layer", slot);
                    return Ok::<(), CommandError>(());
                };
                item.layer = layer;
                cues.push(ImageCue::Layer { slot, layer });
                Ok(())
            },
        )
        .param_names(&["slot", "layer"]);
        reg.effect(
            "image::scale",
            |ctx: &mut Ctx<Image>, slot: String, scale: f64, seconds: f64| {
                positive("image::scale", "scale", scale)?;
                non_negative("image::scale", "seconds", seconds)?;
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                let Some(item) = s.items.iter_mut().find(|i| i.slot == slot) else {
                    warn_empty(ctx, "image::scale", slot);
                    return Ok::<(), CommandError>(());
                };
                item.scale = scale;
                cues.push(ImageCue::Scale {
                    slot,
                    scale,
                    seconds,
                });
                Ok(())
            },
        )
        .param_names(&["slot", "scale", "seconds"])
        .defaults(&[("seconds", Value::Float(0.0))]);
        reg.effect(
            "image::flip",
            |ctx: &mut Ctx<Image>, slot: String, flip: bool| {
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                let Some(item) = s.items.iter_mut().find(|i| i.slot == slot) else {
                    warn_empty(ctx, "image::flip", slot);
                    return Ok::<(), CommandError>(());
                };
                item.flip = flip;
                cues.push(ImageCue::Flip { slot, flip });
                Ok(())
            },
        )
        .param_names(&["slot", "flip"]);
        reg.effect(
            "image::alpha",
            |ctx: &mut Ctx<Image>, slot: String, alpha: f64, seconds: f64| {
                unit_range("image::alpha", "alpha", alpha)?;
                non_negative("image::alpha", "seconds", seconds)?;
                search(ctx)?;
                let (s, cues) = ctx.state_and_cues_mut();
                let Some(item) = s.items.iter_mut().find(|i| i.slot == slot) else {
                    warn_empty(ctx, "image::alpha", slot);
                    return Ok::<(), CommandError>(());
                };
                item.alpha = alpha;
                cues.push(ImageCue::Alpha {
                    slot,
                    alpha,
                    seconds,
                });
                Ok(())
            },
        )
        .param_names(&["slot", "alpha", "seconds"])
        .defaults(&[("seconds", Value::Float(0.0))]);
        reg.query("image::shown", |ctx: &Ctx<Image>, slot: String| {
            search(ctx)?;
            Ok::<_, CommandError>(ctx.state().items.iter().any(|i| i.slot == slot))
        })
        .param_names(&["slot"]);
        reg.query("image::name", |ctx: &Ctx<Image>, slot: String| {
            search(ctx)?;
            let item = ctx.state().items.iter().find(|i| i.slot == slot);
            Ok::<_, CommandError>(item.map(|i| i.name.clone()))
        })
        .param_names(&["slot"]);
    }
}

/// Adds the cost of looking for a slot among the images shown.
fn search(ctx: &Ctx<Image>) -> Result<(), CommandError> {
    ctx.charge(ctx.state().items.len() as u64 / 16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yomi_core::encode_slice;

    // @spec: pkg-image.state.version
    #[test]
    fn version_1_state_reads_as_default_transform_image() {
        let old = ImageStateV1 {
            items: vec![ItemV1 {
                slot: "bg".into(),
                name: "room".into(),
                x: 0.5,
                y: 0.25,
            }],
            cues: vec![OldImageCue::Show {
                slot: "bg".into(),
                fade: 1.0,
            }],
        };
        let raw = encode_slice(&old).unwrap();
        let state = Image::migrate(1, &raw).unwrap();
        assert_eq!(
            state.items,
            vec![Item::new("bg".into(), "room".into(), 0.5, 0.25)]
        );
        assert_eq!(state.items[0].scale, 1.0);
        assert_eq!(state.items[0].alpha, 1.0);
        assert!(Image::migrate(5, &raw).is_err());
    }

    // @spec: pkg-image.state.version
    #[test]
    fn version_2_state_keeps_items_and_drops_cues() {
        let mut item = Item::new("left".into(), "guide".into(), 0.2, 0.0);
        item.scale = 1.5;
        let old = ImageStateV2 {
            items: vec![item.clone()],
            cues: vec![
                OldImageCue::Move {
                    slot: "left".into(),
                    seconds: 0.5,
                },
                OldImageCue::Flip {
                    slot: "left".into(),
                },
            ],
        };
        let raw = encode_slice(&old).unwrap();
        let state = Image::migrate(2, &raw).unwrap();
        assert_eq!(state.items, vec![item]);
    }
}
