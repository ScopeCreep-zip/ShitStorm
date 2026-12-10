//! The compositor's promises: never panic on content, always fill an opaque
//! frame, be deterministic, keep chrome, credits and captions where the
//! layout says, and degrade to text when assets are missing.

#[path = "render/assets.rs"]
mod assets;
mod common;
#[path = "render/composition.rs"]
mod composition;
#[path = "render/design.rs"]
mod design;
#[path = "render/extreme.rs"]
mod extreme;
#[path = "render/golden.rs"]
mod golden;
#[path = "render/layout_plan.rs"]
mod layout_plan;
#[path = "render/overlays.rs"]
mod overlays;
#[path = "render/world_map.rs"]
mod world_map;
