//! The one place the mod meets the Sunrise engine API (`mod_api`, Dev 814d486). Every other file imports the engine
//! through here (`use crate::sunrise::*`), so an SDK migration changes this file: re-export a renamed item under its old
//! name, or put a small shim here, and the rest of the mod stays as it is.
//!
//! What the mod uses: client hooks (GUI and world render, client tick, screens and their mouse and key events, music),
//! GUI drawing (`DrawContext`, `GuiCanvas`, pose ops), retained text (`prepare_text`, `TextMeshRef`), world drawing
//! (`WorldDrawContext`: name tags, posed text, meshes, particles), `Text` and its styles, settings, key mappings,
//! server packets and login hooks for parties, and the `#[sunrise_mod]` entry macro (in lib.rs).

pub use mod_api::*;
pub use mod_api::client::hud_layout::PoseOp;
pub use mod_api::text::TextStyle;
