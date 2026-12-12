use super::cg::{BODY_BOTTOM, LEADING, row, upper};
use super::chrome::{BODY_PX, LEFT, META_PX, RIGHT, column_header};
use crate::canvas::{CREAM, PALE_BLUE, Painter, Rgb, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::map;
use crate::text::Fonts;
use station_contracts::publication::{IncidentItem, IncidentPhase, IncidentSeverity, OutageItem};
use station_products::time;

pub(super) fn incident_status(phase: IncidentPhase) -> (&'static str, Shape, Rgb) {
    match phase {
        IncidentPhase::Disruption => ("DISRUPTION", Shape::Diamond, WARNING_ORANGE),
        IncidentPhase::Recovering => ("RECOVERING", Shape::ArrowUp, CREAM),
        IncidentPhase::Resolved => ("RESOLVED", Shape::Ring, PALE_BLUE),
    }
}

/// Blank when the provider states no severity: unknown is not shown as a
/// rating.
pub(super) fn severity_word(severity: Option<IncidentSeverity>) -> &'static str {
    match severity {
        Some(IncidentSeverity::Minor) => "MINOR",
        Some(IncidentSeverity::Major) => "MAJOR",
        Some(IncidentSeverity::Critical) => "CRITICAL",
        None => "",
    }
}

/// `09:20`, UTC; the column heading or label names the zone once.
pub(super) fn short_time(unix: Option<i64>) -> String {
    unix.map_or_else(
        || "NOT STATED".to_string(),
        |t| time::clock_hms(t)[..5].to_string(),
    )
}

// Incident table columns (R04). Each incident is a row of facts, then its
// title in words on the line below.
pub(super) const INCIDENT_STATUS_X: f32 = 860.0;
pub(super) const INCIDENT_SEVERITY_X: f32 = 1240.0;
const INCIDENT_PITCH_GAP: f32 = 20.0;

fn incident_title_lines(fonts: &mut Fonts, item: &IncidentItem) -> Vec<String> {
    fonts
        .wrap(&upper(&item.title), BODY_PX, &[RIGHT - LEFT], 2)
        .0
}

/// Incidents that fit whole, with their titles.
#[expect(
    clippy::cast_precision_loss,
    reason = "title line counts are at most two"
)]
pub(super) fn incidents_fitted(fonts: &mut Fonts, items: &[IncidentItem]) -> usize {
    let mut y = row(0);
    let mut fitted = 0;
    for item in items {
        let lines = incident_title_lines(fonts, item).len().max(1);
        let last = y + lines as f32 * LEADING;
        if last > BODY_BOTTOM && fitted > 0 {
            break;
        }
        fitted += 1;
        y = last + LEADING + INCIDENT_PITCH_GAP;
    }
    fitted.max(1)
}

/// Provider incidents carry no geography: aligned rows (R04).
#[expect(
    clippy::cast_precision_loss,
    reason = "title line counts are at most two"
)]
pub(super) fn incidents(p: &mut Painter, items: &[IncidentItem]) {
    column_header(
        p,
        &[
            ("PROVIDER", LEFT),
            ("STATUS", INCIDENT_STATUS_X),
            ("PROVIDER SEVERITY", INCIDENT_SEVERITY_X),
            ("UPDATED UTC", -RIGHT),
        ],
    );
    let mut y = row(0);
    for item in items {
        // The provider is the source of the report: step down, do not cut.
        let room = INCIDENT_STATUS_X - LEFT - 24.0;
        let px = p
            .fit(&item.provider, &[BODY_PX, 36.0, META_PX], room)
            .unwrap_or(META_PX);
        p.text_whole(&item.provider, LEFT, y, px, room, TITLE_YELLOW);
        let (label, shape, color) = incident_status(item.phase);
        p.shape(shape, INCIDENT_STATUS_X + 14.0, y - 15.0, 15.0, color);
        p.text(label, INCIDENT_STATUS_X + 42.0, y, BODY_PX, WHITE);
        p.text(
            severity_word(item.provider_severity),
            INCIDENT_SEVERITY_X,
            y,
            BODY_PX,
            WHITE,
        );
        p.text_right(&short_time(item.updated_unix), RIGHT, y, BODY_PX, CREAM);
        let lines = incident_title_lines(p.fonts, item);
        for (index, line) in lines.iter().enumerate() {
            let baseline = y + LEADING * (index + 1) as f32;
            p.text(line, LEFT, baseline, BODY_PX, PALE_BLUE);
        }
        y += LEADING * (lines.len().max(1) + 1) as f32 + INCIDENT_PITCH_GAP;
    }
}

pub(super) fn outage_status(item: &OutageItem) -> (&'static str, Shape, Rgb) {
    match (&item.measured_by, item.ongoing) {
        (Some(_), _) => ("MEASURED", Shape::RingDot, map::ONGOING_FILL),
        (None, true) => ("ONGOING", Shape::Diamond, WARNING_ORANGE),
        (None, false) => ("ENDED", Shape::Ring, PALE_BLUE),
    }
}

pub(super) fn outage_interval(item: &OutageItem) -> String {
    match (item.ongoing, item.started_unix, item.ended_unix) {
        (true, start, _) => format!("SINCE {}", short_time(start)),
        (false, start, end) => format!("{}-{}", short_time(start), short_time(end)),
    }
}

/// `name` as it fits `room` at `px` (docs/08 "Text that does not fit"):
/// whole, else a network's code and registry name without the
/// parentheses ("AS38019 CMNET-V4TIANJIN-AS-AP"), else the registry name
/// alone, the source's own short form. A name that still does not fit is
/// drawn whole and fails validation.
pub(super) fn short_name(p: &mut Painter, name: &str, px: f32, room: f32) -> String {
    let mut forms = vec![name.to_string()];
    if let Some((code, rest)) = name.split_once(" (")
        && let Some(handle) = rest.strip_suffix(')')
    {
        forms.push(format!("{code} {handle}"));
        forms.push(handle.to_string());
    }
    forms
        .iter()
        .find(|f| p.measure(f, px) <= room)
        .unwrap_or(&forms[0])
        .clone()
}

/// A band row's name as it fits `room`. A network IODA
/// relates to several countries says so after its short name ("AS61317
/// ASDETUK · SEVERAL COUNTRIES"), since it has no one place to mark; one
/// related to a single country names it ("· SINGAPORE": a country too
/// small for the 1:110m map), by its code when the name leaves no room
/// ("MOBILEONELTD-AS-AP · SG"); one related to none is listed by name
/// alone, unknown.
pub(super) fn band_name(p: &mut Painter, item: &OutageItem, room: f32) -> String {
    // A network's registry name is set in capitals whole, as on the map.
    let name = if item.entity_type == "network" {
        item.entity_name.to_uppercase()
    } else {
        upper(&item.entity_name)
    };
    let places = match item.countries.as_slice() {
        _ if item.entity_type != "network" => return name,
        [] => return name,
        [one] => [upper(&one.name), one.code.clone()],
        _ => ["SEVERAL COUNTRIES".to_string(), "SEVERAL".to_string()],
    };
    let [long, short] = places.map(|place| {
        let place = format!(" · {place}");
        let width = p.measure(&place, BODY_PX);
        let short = short_name(p, &name, BODY_PX, room - width);
        format!("{short}{place}")
    });
    if p.measure(&long, BODY_PX) <= room {
        long
    } else {
        short
    }
}

// Outage table columns.
const OUTAGE_CODE_X: f32 = 860.0;
const OUTAGE_STATUS_X: f32 = 1140.0;

fn joined(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A page of outages none of which a provider or authority reported is
/// the calm radar: measured signals alone, or nothing at all.
pub(super) fn calm_page(items: &[OutageItem]) -> bool {
    items.iter().all(|i| i.measured_by.is_some())
}

/// Table rows the calm statement takes above any measured rows.
pub(super) const CALM_ROWS: usize = 2;

/// The calm radar's statement. With nothing measured the page's credits
/// are the monitors that report nothing; with measured signals it names
/// the measurement and how many places it marks, and says calm only when
/// monitors beside the measurement credit the page.
pub(super) fn calm_line(credits: &[String], measured: &[OutageItem]) -> String {
    if measured.is_empty() {
        return upper(&format!(
            "Calm: no outages reported by {}.",
            joined(credits)
        ));
    }
    let mut names: Vec<String> = Vec::new();
    for name in measured.iter().filter_map(|i| i.measured_by.clone()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let verb = if names.len() == 1 {
        "measures"
    } else {
        "measure"
    };
    let n = measured.len();
    // How many countries the drops are in, when each is a country or a
    // network placed in one (docs/08 "Network outages placed by country").
    let codes: Option<Vec<&str>> = measured
        .iter()
        .map(|i| match i.network_country() {
            Some(country) => Some(country.code.as_str()),
            None => (i.entity_type == "country").then_some(i.entity_code.as_str()),
        })
        .collect();
    let countries = codes.map(|mut codes| {
        codes.sort_unstable();
        codes.dedup();
        codes.len()
    });
    // Places by name, up to two or all in one country (docs/08 "Names,
    // not counts"); more are counted here and named in the rows below the
    // map and on the zooms that follow.
    // Countries first, so a network in one of them is said to be there.
    let mut ordered: Vec<&OutageItem> = measured.iter().collect();
    ordered.sort_by_key(|i| i.network_country().is_some());
    let places: Vec<String> = ordered.iter().map(|i| place_phrase(i, &ordered)).collect();
    let where_ = match (countries, n) {
        (_, 1 | 2) | (Some(1), _) => joined(&places),
        (Some(c), _) => format!("{c} countries"),
        (None, _) => format!("{n} areas"),
    };
    let drops = if n == 1 {
        "a connectivity drop"
    } else {
        "connectivity drops"
    };
    // Calm is the monitors' statement: a page credited to the measurement
    // alone (beside provider incidents on their own page) states only it.
    let measurement = format!("{} {verb} {drops} in {where_}.", joined(&names));
    if credits.iter().all(|c| names.contains(c)) {
        return upper(&measurement);
    }
    upper(&format!("Calm: no provider outages. {measurement}"))
}

/// How a measured drop's place is said: a country by name, a network
/// placed in one by its handle and that country ("the TUNISIE-TELECOM
/// network in Tunisia", or "there" when the country is named too),
/// anything else by its name. A network's handle is a registry name, set
/// in capitals whole (`upper` keeps mixed-case hyphenated words).
fn place_phrase(item: &OutageItem, all: &[&OutageItem]) -> String {
    let Some(country) = item.network_country() else {
        return item.entity_name.clone();
    };
    let handle = item.network_handle().to_uppercase();
    if all
        .iter()
        .any(|o| o.entity_type == "country" && o.entity_code == country.code)
    {
        format!("the {handle} network there")
    } else {
        format!("the {handle} network in {}", country.name)
    }
}

/// Footer note of a calm radar page.
pub(super) const CALM_NOTE: &str = "No report is not the same as no risk.";

/// The calm statement over the map or table, at most two lines; text that
/// does not fit is recorded and the page refused.
pub(super) fn calm(
    p: &mut Painter,
    credits: &[String],
    measured: &[OutageItem],
    left: f32,
    first_baseline: f32,
    width: f32,
) {
    p.paragraph(
        &calm_line(credits, measured),
        left,
        first_baseline,
        BODY_PX,
        LEADING,
        width,
        2,
        TITLE_YELLOW,
    );
}

fn outage_row(p: &mut Painter, item: &OutageItem, y: f32) {
    p.text_whole(
        &upper(&item.entity_name),
        LEFT,
        y,
        BODY_PX,
        OUTAGE_CODE_X - LEFT - 24.0,
        WHITE,
    );
    // Codes (ISO 3166, AS numbers) exactly as published.
    p.text_whole(
        &item.entity_code,
        OUTAGE_CODE_X,
        y,
        BODY_PX,
        OUTAGE_STATUS_X - OUTAGE_CODE_X - 24.0,
        CREAM,
    );
    let (label, shape, color) = outage_status(item);
    p.shape(shape, OUTAGE_STATUS_X + 14.0, y - 15.0, 15.0, color);
    p.text(label, OUTAGE_STATUS_X + 42.0, y, BODY_PX, WHITE);
    if item.measured_by.is_none() {
        p.text_right(&outage_interval(item), RIGHT, y, BODY_PX, CREAM);
    }
}

/// Outages as aligned rows (R04): the page for items without geography,
/// and the fallback when no map is loaded. The calm radar's text form is
/// its statement, then any measured rows below it.
pub(super) fn outages(p: &mut Painter, items: &[OutageItem], credits: &[String]) -> &'static str {
    if calm_page(items) {
        calm(p, credits, items, LEFT, row(0), RIGHT - LEFT);
        for (index, item) in items.iter().enumerate() {
            outage_row(p, item, row(CALM_ROWS + index));
        }
        return CALM_NOTE;
    }
    column_header(
        p,
        &[
            ("REGION OR NETWORK", LEFT),
            ("CODE", OUTAGE_CODE_X),
            ("STATUS", OUTAGE_STATUS_X),
            ("UTC", -RIGHT),
        ],
    );
    for (index, item) in items.iter().enumerate() {
        outage_row(p, item, row(index));
    }
    "Measured connectivity outages by region or network."
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(name: &str) -> OutageItem {
        OutageItem {
            event_id: format!("country:{name}"),
            entity_type: "country".into(),
            entity_code: name[..2].to_ascii_uppercase(),
            entity_name: name.into(),
            scope: None,
            cause: None,
            ongoing: true,
            started_unix: None,
            ended_unix: None,
            credit_ids: Vec::new(),
            overflow_credit_ids: Vec::new(),
            coverage: None,
            units: None,
            measured_by: Some("IODA".into()),
            window_start_unix: None,
            window_end_unix: None,
            countries: Vec::new(),
        }
    }

    #[test]
    fn measured_places_are_named_up_to_two_and_counted_only_beyond() {
        let ioda = ["IODA".to_string()];
        assert_eq!(
            calm_line(&ioda, &[measured("Tunisia")]),
            "IODA MEASURES A CONNECTIVITY DROP IN TUNISIA."
        );
        assert_eq!(
            calm_line(&ioda, &[measured("Tunisia"), measured("Libya")]),
            "IODA MEASURES CONNECTIVITY DROPS IN TUNISIA AND LIBYA."
        );
        assert_eq!(
            calm_line(
                &ioda,
                &[measured("Tunisia"), measured("Libya"), measured("Chad")]
            ),
            "IODA MEASURES CONNECTIVITY DROPS IN 3 COUNTRIES."
        );
    }

    fn network(code: &str, handle: &str, country: (&str, &str)) -> OutageItem {
        OutageItem {
            event_id: format!("asn:{code}"),
            entity_type: "network".into(),
            entity_code: format!("AS{code}"),
            entity_name: format!("AS{code} ({handle})"),
            countries: vec![station_contracts::publication::NetworkCountry {
                code: country.0.into(),
                name: country.1.into(),
            }],
            ..measured("Tunisia")
        }
    }

    #[test]
    fn a_network_placed_in_a_country_is_named_with_it_and_counted_by_country() {
        let ioda = ["IODA".to_string()];
        let tunisie = network("327934", "Tunisie-Telecom", ("TN", "Tunisia"));
        let tunisia = OutageItem {
            entity_code: "TN".into(),
            ..measured("Tunisia")
        };
        assert_eq!(
            calm_line(&ioda, &[tunisie.clone(), tunisia.clone()]),
            "IODA MEASURES CONNECTIVITY DROPS IN TUNISIA AND THE TUNISIE-TELECOM NETWORK THERE."
        );
        assert_eq!(
            calm_line(&ioda, std::slice::from_ref(&tunisie)),
            "IODA MEASURES A CONNECTIVITY DROP IN THE TUNISIE-TELECOM NETWORK IN TUNISIA."
        );
        let wide = [
            tunisia,
            tunisie,
            network("26548", "PUREVOLTAGE-INC", ("US", "United States")),
            network("4773", "MOBILEONELTD-AS-AP", ("SG", "Singapore")),
        ];
        assert_eq!(
            calm_line(&ioda, &wide),
            "IODA MEASURES CONNECTIVITY DROPS IN 3 COUNTRIES."
        );
    }
}
