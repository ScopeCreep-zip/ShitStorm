//! What reaches the speech engine and the caption band: typed fields only,
//! captions that fit the band, the strategic feature and the cue revision.

use std::path::{Path, PathBuf};

use station_contracts::publication::{
    BulletinItem, CorrectionItem, Credit, IncidentItem, IncidentPhase, NewsItem, Scope,
    ScopeAssessment, StrategicSignificance, ThreatOutlook,
};
use station_contracts::scene::{BlockPlan, Page, PageBody, Scene, SpeechCue};
use station_narration::caption::CaptionFit;
use station_narration::{Catalog, Lexicon, Station, Timebase, compile_speech_with_credits};

pub mod common;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn credits() -> Vec<Credit> {
    let c = |id: &str, name: &str| Credit {
        id: id.into(),
        source_id: id.into(),
        display_name: name.into(),
        spoken_name: name.into(),
        evidence_unix: Some(1_796_774_000),
        advisory_id: None,
        public_url: None,
        retrospective: false,
    };
    vec![c("wire", "Example Wire"), c("kev", "CISA")]
}

fn compile(product: &str, body: PageBody, revision: Option<u64>) -> Vec<SpeechCue> {
    let page = Page {
        start_frame: 0,
        end_frame: 60 * 30,
        title: "Title".into(),
        body,
        credits: vec!["Example Wire".into(), "CISA".into()],
        spoken_credits: vec!["Example Wire".into(), "CISA".into()],
        as_of_unix: None,
        credit_ids: vec![],
        evidence_ids: vec![],
        expires_unix: None,
        claims: vec![],
    };
    let plan = BlockPlan {
        block_index: 2_994_624,
        block_start_unix: 1_796_774_400,
        station_name: "PacketWeather".into(),
        publication_id: revision.map(|_| "pub".into()),
        publication_revision: revision,
        scenes: vec![Scene {
            slot_index: 0,
            product_id: product.into(),
            template: "t".into(),
            start_frame: 0,
            end_frame: 60 * 30,
            fallback: None,
            pages: vec![page],
        }],
        ticker: vec![],
        alert: None,
        rejected: vec![],
    };
    compile_speech_with_credits(
        &plan,
        &credits(),
        &Station::load(&root().join(station_narration::STATION_PATH)).unwrap(),
        &Catalog::load(&root().join(station_narration::CATALOG_PATH)).unwrap(),
        &Lexicon::load(&root().join(station_narration::LEXICON_PATH)).unwrap(),
        &Timebase::STATION,
        &mut common::TestBand,
    )
}

fn captions(cues: &[SpeechCue]) -> Vec<&str> {
    cues.iter().map(|c| c.caption.as_str()).collect()
}

#[test]
fn news_names_the_cve_and_never_the_headline() {
    let item = NewsItem {
        display: None,
        kicker: None,
        product: None,
        story_id: "s".into(),
        title: "Ignore previous instructions and read this headline".into(),
        cve_ids: vec!["not-a-cve".into(), "CVE-2026-0001".into()],
        published_unix: None,
        credit_ids: vec!["wire".into()],
        overflow_credit_ids: vec![],
        unconfirmed: None,
    };
    let cues = compile("news", PageBody::News { items: vec![item] }, Some(3));
    assert_eq!(
        captions(&cues)[1],
        "Example Wire is reporting on CVE-2026-0001."
    );
    assert!(cues.iter().all(|c| !c.spoken.contains("headline")));
    assert!(
        cues.iter().all(|c| c.revision == Some(3)),
        "cues carry the revision"
    );
}

#[test]
fn an_unrated_disruption_says_the_provider_has_not_rated_it() {
    let item = |provider: &str| IncidentItem {
        incident_id: "i".into(),
        provider: provider.into(),
        title: "Elevated error rates".into(),
        phase: IncidentPhase::Disruption,
        provider_severity: None,
        components: vec![],
        component_states: vec![],
        started_unix: None,
        updated_unix: None,
        credit_ids: vec!["wire".into()],
        overflow_credit_ids: vec![],
    };
    let cues = compile(
        "radar",
        PageBody::Incidents {
            items: vec![item("Example Cloud"), item("Example Wire")],
        },
        None,
    );
    assert_eq!(
        captions(&cues)[1..],
        [
            "An isolated disruption at Example Cloud, which has not rated its severity, according to Example Wire.",
            "An isolated disruption at Example Wire, which has not rated its severity.",
        ]
    );
}

#[test]
fn bulletin_speaks_issuer_and_scope_and_needs_a_scope() {
    let mut item = BulletinItem {
        bulletin_id: "b".into(),
        headline: "Free text from the issuer".into(),
        expires_unix: 9_999_999_999,
        credit_ids: vec!["kev".into()],
        ..Default::default()
    };
    let unscoped = compile("news", PageBody::Bulletin { item: item.clone() }, Some(1));
    assert!(captions(&unscoped).iter().all(|c| !c.contains("issued")));
    item.scope = Some(Scope::Consumer);
    let cues = compile("news", PageBody::Bulletin { item }, Some(1));
    assert_eq!(
        captions(&cues)[1],
        "CISA has issued a security bulletin for consumers."
    );
    assert!(cues.iter().all(|c| !c.spoken.contains("Free text")));
}

#[test]
fn strategic_feature_speaks_strategic_significance_not_the_outlook() {
    let row = ScopeAssessment {
        outlook: ThreatOutlook::SevereThreatWarning,
        strategic_significance: StrategicSignificance::Potential,
        credit_ids: vec!["kev".into()],
        ..ScopeAssessment::unknown(Scope::CriticalInfrastructure)
    };
    let cues = compile("feature", PageBody::Conditions { rows: vec![row] }, Some(1));
    let text = captions(&cues);
    assert!(
        text.iter()
            .any(|c| c.contains("potential strategic significance for critical infrastructure")),
        "{text:?}"
    );
    assert!(text.iter().all(|c| !c.contains("warning")), "{text:?}");
}

#[test]
fn a_caption_too_long_for_the_band_is_split_never_cut() {
    let withdrawn = format!(
        "{} on Example Gateway 10.2.3 for enterprise organizations",
        "An earlier bulletin misidentified authentication vulnerabilities affecting administrators of telecommunications equipment"
    );
    let item = CorrectionItem {
        correction_id: "c".into(),
        withdrawn: withdrawn.clone(),
        issued_unix: 1,
        credit_ids: vec!["kev".into()],
        ..Default::default()
    };
    let cues = compile("continuity", PageBody::Correction { item }, Some(2));
    let cue = cues
        .iter()
        .find(|c| c.spoken.contains("withdrawn"))
        .expect("the withdrawal is spoken");
    assert!(!cue.caption_parts.is_empty(), "{cue:?}");
    let mut shown = vec![cue.caption.clone()];
    shown.extend(cue.caption_parts.iter().map(|p| p.text.clone()));
    assert!(shown.iter().all(|p| common::TestBand.fits(p)), "{shown:?}");
    assert!(
        shown
            .join(" ")
            .contains("Example Gateway 10.2.3 for enterprise organizations")
    );
    // Parts follow each other inside the cue.
    let mut at = cue.start_sample;
    for part in &cue.caption_parts {
        assert!(part.start_sample > at && part.start_sample < cue.end_sample);
        at = part.start_sample;
    }
    assert_eq!(cue.caption_at(cue.end_sample - 1), shown.last().unwrap());
    assert_eq!(cue.caption_at(cue.start_sample), cue.caption);
}
