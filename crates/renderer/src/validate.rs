//! Scene validation (04 "Scene grammar and composition": text shaping,
//! glyph coverage, collision, safe area and maximum line counts).
//!
//! A page is validated by laying it out exactly as it would air while a
//! `IssueLog` collects every problem: text that did not fit its lines or
//! its column, a character no loaded face covers, items or credits left
//! out, text outside its clip or the title-safe area, and two text runs
//! drawn over each other. A page with any issue cannot be presented
//! accurately; the product compiler replaces it (smaller pages, or the
//! product's source status) instead of airing it with a cut.

use std::fmt;

/// One reason a page cannot be presented accurately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// Text that needed more lines or more width than its layout gives it.
    Cut { text: String },
    /// A character that no loaded face draws (it would show as a box).
    MissingGlyph { ch: char },
    /// Items or credits of the page the layout had no room for.
    Hidden { what: &'static str, count: usize },
    /// Text running outside its clip box or the title-safe area.
    Clipped { text: String },
    /// Two text runs drawn over each other.
    Collision { first: String, second: String },
    /// Text the on-air guard refuses (`station_contracts::on_air`): a raw
    /// CVSS vector, or a count where names fit.
    Refused { reason: String },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Issue::Cut { text } => write!(f, "text does not fit: `{text}`"),
            Issue::MissingGlyph { ch } => write!(f, "no glyph for U+{:04X}", u32::from(*ch)),
            Issue::Hidden { what, count } => write!(f, "{count} {what} not shown"),
            Issue::Clipped { text } => write!(f, "text outside its area: `{text}`"),
            Issue::Collision { first, second } => {
                write!(f, "text collides: `{first}` and `{second}`")
            }
            Issue::Refused { reason } => write!(f, "{reason}"),
        }
    }
}

/// A drawn text run: its text and box (left, top, right, bottom).
#[derive(Debug, Clone)]
struct TextBox {
    text: String,
    rect: [f32; 4],
}

/// Pixels two boxes may share before they count as colliding: anti-aliased
/// edges and drop shadows touch at fixed leading.
const TOLERANCE: f32 = 2.0;

/// Collects issues while active; inactive it keeps nothing, so ordinary
/// drawing costs nothing extra.
#[derive(Debug, Default)]
pub struct IssueLog {
    active: bool,
    issues: Vec<Issue>,
    boxes: Vec<TextBox>,
}

impl IssueLog {
    pub fn start(&mut self) {
        self.active = true;
        self.issues.clear();
        self.boxes.clear();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Stop recording for a measurement that is not part of the page;
    /// pass the result to `resume`.
    pub fn pause(&mut self) -> bool {
        std::mem::replace(&mut self.active, false)
    }

    pub fn resume(&mut self, active: bool) {
        self.active = active;
    }

    pub fn push(&mut self, issue: Issue) {
        if self.active && !self.issues.contains(&issue) {
            self.issues.push(issue);
        }
    }

    /// Note a text run drawn at `rect` inside `bounds` (its clip, narrowed to
    /// the title-safe area on a full frame).
    pub fn text(&mut self, text: &str, rect: [f32; 4], bounds: [f32; 4]) {
        if !self.active || text.trim().is_empty() {
            return;
        }
        if let Some(reason) = station_contracts::on_air::refusal(text) {
            self.push(Issue::Refused { reason });
        }
        let [left, top, right, bottom] = rect;
        let [b_left, b_top, b_right, b_bottom] = bounds;
        if left < b_left - TOLERANCE
            || right > b_right + TOLERANCE
            || top < b_top - TOLERANCE
            || bottom > b_bottom + TOLERANCE
        {
            self.push(Issue::Clipped { text: text.into() });
        }
        self.boxes.push(TextBox {
            text: text.into(),
            rect,
        });
    }

    /// The text runs noted so far, with their boxes.
    #[cfg(test)]
    pub fn runs(&self) -> Vec<(String, [f32; 4])> {
        self.boxes
            .iter()
            .map(|b| (b.text.clone(), b.rect))
            .collect()
    }

    /// Stop recording and return every issue, collisions included.
    pub fn finish(&mut self) -> Vec<Issue> {
        self.active = false;
        let boxes = std::mem::take(&mut self.boxes);
        let mut issues = std::mem::take(&mut self.issues);
        for (index, a) in boxes.iter().enumerate() {
            for b in &boxes[index + 1..] {
                if overlaps(a.rect, b.rect) {
                    let issue = Issue::Collision {
                        first: a.text.clone(),
                        second: b.text.clone(),
                    };
                    if !issues.contains(&issue) {
                        issues.push(issue);
                    }
                }
            }
        }
        issues
    }
}

/// Whether two runs share space, or sit on one line closer than a gutter
/// of one character cell (half the smaller run's cell height, the width of
/// every bundled strike's cell or wider) without touching: table columns
/// keep at least that gutter, while a run that continues another at its
/// pen position (an inline label) touches it.
fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    let x = a[2].min(b[2]) - a[0].max(b[0]);
    let y = a[3].min(b[3]) - a[1].max(b[1]);
    if x > TOLERANCE && y > TOLERANCE {
        return true;
    }
    let shorter = (a[3] - a[1]).min(b[3] - b[1]);
    let gap = -x;
    y > shorter / 2.0 && gap > TOLERANCE && gap < shorter / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_runs_and_runs_outside_their_area_are_issues() {
        let mut record = IssueLog::default();
        record.start();
        let bounds = [0.0, 0.0, 1000.0, 1000.0];
        record.text("left", [10.0, 10.0, 200.0, 50.0], bounds);
        // Same baseline, starts where the first ends: touching is fine.
        record.text("next", [200.0, 10.0, 300.0, 50.0], bounds);
        // The following line at fixed leading touches only by the tolerance.
        record.text("below", [10.0, 49.0, 200.0, 90.0], bounds);
        // A column a full gutter (half the 40 px cell) to the right.
        record.text("column", [320.0, 10.0, 400.0, 50.0], bounds);
        assert_eq!(record.finish(), Vec::<Issue>::new());

        record.start();
        record.text("cell", [10.0, 10.0, 200.0, 50.0], bounds);
        record.text("crowded", [212.0, 10.0, 300.0, 50.0], bounds);
        assert!(record.finish().contains(&Issue::Collision {
            first: "cell".into(),
            second: "crowded".into()
        }));

        record.start();
        record.text("one", [10.0, 10.0, 200.0, 50.0], bounds);
        record.text("two", [150.0, 20.0, 400.0, 60.0], bounds);
        record.text("wide", [900.0, 100.0, 1100.0, 140.0], bounds);
        let issues = record.finish();
        assert!(issues.contains(&Issue::Collision {
            first: "one".into(),
            second: "two".into()
        }));
        assert!(issues.contains(&Issue::Clipped {
            text: "wide".into()
        }));
    }
}
