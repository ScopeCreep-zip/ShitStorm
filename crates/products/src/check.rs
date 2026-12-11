//! The structural promises every compiled plan keeps.

use station_contracts::scene::BlockPlan;
use station_playout::Rundown;

use crate::needs_credit;

/// Check the structural promises of a plan against its rundown: one scene
/// per cue in order, each starting where the one before ends, a held cue's
/// scene on its frames, pages tiling each scene, and the block ending on a
/// whole second. Returns every violation.
pub fn check_plan(plan: &BlockPlan, rundown: &Rundown) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    if plan.scenes.len() != rundown.cues.len() {
        problems.push(format!(
            "{} scenes for {} cues",
            plan.scenes.len(),
            rundown.cues.len()
        ));
    }
    let mut cursor = 0;
    for (scene, cue) in plan.scenes.iter().zip(&rundown.cues) {
        let name = &scene.product_id;
        if scene.slot_index != cue.slot_index {
            problems.push(format!("scene `{name}` is out of the order"));
        }
        if cue
            .held
            .is_some_and(|held| held != (scene.start_frame, scene.end_frame))
        {
            problems.push(format!("scene `{name}` is not on its held frames"));
        }
        if scene.start_frame != cursor {
            problems.push(format!(
                "scene `{name}` starts at {} not {cursor}",
                scene.start_frame
            ));
        }
        cursor = scene.end_frame;
        if scene.pages.is_empty() {
            problems.push(format!("scene `{name}` has no pages"));
        }
        let mut page_cursor = scene.start_frame;
        for page in &scene.pages {
            if page.start_frame != page_cursor || page.end_frame <= page.start_frame {
                problems.push(format!("scene `{name}` has a gap, overlap or empty page"));
            }
            page_cursor = page.end_frame;
            if needs_credit(&page.body) && page.credits.is_empty() {
                problems.push(format!(
                    "scene `{name}` has a sourced page without a credit"
                ));
            }
            if page.credits.len() != page.spoken_credits.len() {
                problems.push(format!("scene `{name}` has mismatched spoken credits"));
            }
        }
        if page_cursor != scene.end_frame {
            problems.push(format!(
                "pages of `{name}` end at {page_cursor} not {}",
                scene.end_frame
            ));
        }
    }
    let fps = u64::from(rundown.timebase.fps.max(1));
    if !plan.frames().is_multiple_of(fps) {
        problems.push(format!(
            "the block's {} frames are not whole seconds",
            plan.frames()
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}
