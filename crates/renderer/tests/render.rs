//! The compositor's promises: never panic on content, always fill an opaque
//! frame, be deterministic, keep chrome, credits and captions where the
//! layout says, and degrade to text when assets are missing.

#[path = "render/assets.rs"]
mod assets;
#[path = "render/calm_radar.rs"]
mod calm_radar;
mod common;
#[path = "render/composition.rs"]
mod composition;
#[path = "render/design.rs"]
mod design;
#[path = "render/extreme.rs"]
mod extreme;
#[path = "render/golden.rs"]
mod golden;
#[path = "render/history.rs"]
mod history;
#[path = "render/hour.rs"]
mod hour;
#[path = "render/information.rs"]
mod information;
#[path = "render/kev_action.rs"]
mod kev_action;
#[path = "render/layout_plan.rs"]
mod layout_plan;
#[path = "render/live_briefing.rs"]
mod live_briefing;
#[path = "render/live_information.rs"]
mod live_information;
#[path = "render/network_zoom.rs"]
mod network_zoom;
#[path = "render/overlays.rs"]
mod overlays;
#[path = "render/up_next.rs"]
mod up_next;
#[path = "render/world_map.rs"]
mod world_map;
