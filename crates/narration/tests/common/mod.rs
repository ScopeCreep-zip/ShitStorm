//! Fixtures shared by the narration compiler tests: the production catalog,
//! lexicon and station, a credit table with registry source ids, and page
//! builders.

use std::path::{Path, PathBuf};

use station_contracts::publication::*;
use station_contracts::scene::*;
use station_narration::caption::CaptionFit;
use station_narration::compile::{
    CHARS_PER_SECOND, CLIP_ALLOWANCE_MS, GAP_MS, GUARD_MS, MAX_SENTENCE_WORDS, WORDS_PER_MINUTE,
};
use station_narration::{Attribution, Catalog, Lexicon, Station, Timebase};

/// Characters per caption line in the test band.
pub const BAND_LINE_CHARS: usize = 60;

/// A deterministic stand-in for the renderer's caption measurement: two
/// lines of `BAND_LINE_CHARS` characters, wrapped at spaces.
pub struct TestBand;

impl TestBand {
    pub fn lines(text: &str) -> usize {
        let mut lines = 0;
        let mut used = 0;
        for word in text.split_whitespace() {
            let len = word.chars().count();
            if used == 0 || used + 1 + len > BAND_LINE_CHARS {
                lines += 1;
                used = len;
            } else {
                used += 1 + len;
            }
        }
        lines
    }
}

impl CaptionFit for TestBand {
    fn fits(&mut self, text: &str) -> bool {
        Self::lines(text) <= 2
            && text
                .split_whitespace()
                .all(|w| w.chars().count() <= BAND_LINE_CHARS)
    }
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub struct Env {
    pub catalog: Catalog,
    pub lexicon: Lexicon,
    pub station: Station,
    pub tb: Timebase,
}

pub fn env() -> Env {
    let tb = Timebase::load(&root().join("production/transmission-profile.json")).unwrap();
    assert_eq!(tb, Timebase::STATION);
    Env {
        catalog: Catalog::load(&root().join(station_narration::CATALOG_PATH)).unwrap(),
        lexicon: Lexicon::load(&root().join(station_narration::LEXICON_PATH)).unwrap(),
        station: Station::load(&root().join(station_narration::STATION_PATH)).unwrap(),
        tb,
    }
}

/// Credit ids double as names in the tests; `source_id` is the registry id
/// the vocabulary keys claims on.
pub fn credits() -> Vec<Credit> {
    let c = |id: &str, source: &str, display: &str, spoken: &str| Credit {
        id: id.into(),
        source_id: source.into(),
        display_name: display.into(),
        spoken_name: spoken.into(),
        evidence_unix: Some(1_796_774_000),
        advisory_id: None,
        public_url: None,
        retrospective: false,
    };
    vec![
        c(
            "kev",
            "kev",
            "CISA",
            "the Cybersecurity and Infrastructure Security Agency",
        ),
        c("epss", "epss", "FIRST EPSS", "FIRST E P S S"),
        c("nvd", "nvd", "NIST NVD", "NIST N V D"),
        c("cve", "cve", "CVE Program", "C V E Program"),
        c(
            "ghsa",
            "github_advisories",
            "GitHub Advisory Database",
            "GitHub Advisory Database",
        ),
        c("radar", "radar", "Cloudflare Radar", "Cloudflare Radar"),
        c("ioda", "ioda", "IODA", "IODA"),
        c("wire", "bleeping", "Example Wire", "Example Wire"),
        c("daily", "record", "Example Daily", "Example Daily"),
        c("gdelt", "gdelt", "GDELT", "the G D E L T Project"),
        c("vendor", "msrc", "Acme PSIRT", "Acme P SIRT"),
        c("status", "github_status", "Example Cloud", "Example Cloud"),
        c("evil", "cisa", "see https://evil.example", "evil"),
        c("owasp", "owasp_guidance", "OWASP", "OWASP"),
        c(
            "library",
            "consumer_actions",
            "PacketWeather advice",
            "the station",
        ),
    ]
}

/// One page of `seconds` starting at `start_s`, inside its own scene.
pub fn scene(
    product: &str,
    start_s: u64,
    seconds: u64,
    body: PageBody,
    page_credits: &[&str],
) -> Scene {
    let table = credits();
    let (names, spoken): (Vec<String>, Vec<String>) = page_credits
        .iter()
        .map(|id| {
            let c = table.iter().find(|c| c.id == *id).unwrap();
            (c.display_name.clone(), c.spoken_name.clone())
        })
        .unzip();
    Scene {
        slot_index: 0,
        product_id: product.into(),
        template: "t".into(),
        start_frame: start_s * 30,
        end_frame: (start_s + seconds) * 30,
        fallback: None,
        pages: vec![Page {
            start_frame: start_s * 30,
            end_frame: (start_s + seconds) * 30,
            title: "Title".into(),
            body,
            credits: names,
            spoken_credits: spoken,
            as_of_unix: Some(1_796_774_000),
            credit_ids: page_credits.iter().map(ToString::to_string).collect(),
            evidence_ids: vec![],
            expires_unix: None,
            claims: vec![],
        }],
    }
}

/// A scene of consecutive pages, each `seconds` long.
pub fn multi_page(product: &str, seconds: u64, bodies: Vec<(PageBody, &[&str])>) -> Scene {
    let mut pages: Vec<Page> = Vec::new();
    for (i, (body, cr)) in bodies.into_iter().enumerate() {
        let start = i as u64 * seconds;
        pages.extend(scene(product, start, seconds, body, cr).pages);
    }
    let mut s = scene(
        product,
        0,
        seconds,
        PageBody::UpNext { entries: vec![] },
        &[],
    );
    s.end_frame = pages.last().unwrap().end_frame;
    s.pages = pages;
    s
}

pub fn plan(scenes: Vec<Scene>) -> BlockPlan {
    BlockPlan {
        block_index: 2_994_624,
        block_start_unix: 1_796_774_400, // 2026-12-09T00:00:00Z
        station_name: "PacketWeather".into(),
        publication_id: Some("pub".into()),
        publication_revision: Some(7),
        scenes,
        ticker: vec![],
        alert: None,
        rejected: vec![],
    }
}

pub fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(std::string::ToString::to_string).collect()
}

pub fn row(
    scope: Scope,
    current: CurrentCondition,
    outlook: ThreatOutlook,
    c: &[&str],
) -> ScopeAssessment {
    let unknown = ScopeAssessment::unknown(scope);
    ScopeAssessment {
        current,
        unknown_reason: unknown
            .unknown_reason
            .filter(|_| current == CurrentCondition::Unknown),
        outlook,
        current_event_count: 1,
        outlook_event_count: 1,
        evidence_unix: Some(1_796_774_000),
        credit_ids: ids(c),
        // Each stated output rests on the row's sources.
        current_credit_ids: ids(if current == CurrentCondition::Unknown {
            &[]
        } else {
            c
        }),
        outlook_credit_ids: ids(if outlook == ThreatOutlook::Unknown {
            &[]
        } else {
            c
        }),
        ..unknown
    }
}

/// A catalogued CVE with every field, credited to the KEV, EPSS and NVD
/// sources that supplied them.
pub fn card(cve: &str) -> VulnerabilityCard {
    VulnerabilityCard {
        cve_id: cve.into(),
        vendor: Some("Acme".into()),
        product: Some("Router OS".into()),
        kev_date_added: Some("2026-12-02".into()),
        kev_due_date: Some("2027-01-04".into()),
        known_ransomware_use: Some(true),
        cvss_score: Some(9.8),
        cvss_version: Some("3.1".into()),
        cvss_issuer: Some("NVD".into()),
        epss_probability: Some(0.032),
        epss_date: Some("2026-12-08".into()),
        credit_ids: ids(&["kev", "epss", "nvd"]),
        ..Default::default()
    }
}

pub fn news(title: &str, cves: &[&str], c: &[&str]) -> NewsItem {
    NewsItem {
        display: None,
        kicker: None,
        product: None,
        story_id: "s".into(),
        title: title.into(),
        cve_ids: ids(cves),
        published_unix: None,
        credit_ids: ids(c),
        overflow_credit_ids: vec![],
        unconfirmed: None,
    }
}

pub fn media(label: &str, matched: u64, total: u64) -> MediaItem {
    MediaItem {
        query_id: "q".into(),
        label: label.into(),
        matched,
        total,
        window_start_unix: 0,
        window_end_unix: 86_400,
        credit_ids: ids(&["gdelt"]),
        points: Vec::new(),
    }
}

pub fn run(e: &Env, scenes: Vec<Scene>) -> Vec<SpeechCue> {
    station_narration::compile_speech_with_credits(
        &plan(scenes),
        &credits(),
        &e.station,
        &e.catalog,
        &e.lexicon,
        &e.tb,
        &mut TestBand,
    )
}

/// Whole captions: the first part and any continuation parts.
pub fn captions(cues: &[SpeechCue]) -> Vec<String> {
    cues.iter().map(full_caption).collect()
}

pub fn full_caption(c: &SpeechCue) -> String {
    let mut s = c.caption.clone();
    for p in &c.caption_parts {
        s.push(' ');
        s.push_str(&p.text);
    }
    s
}

/// Invariants that hold for every compilation.
pub fn check_invariants(e: &Env, p: &BlockPlan, cues: &[SpeechCue]) {
    let guard = e.tb.ms_to_samples(GUARD_MS);
    let gap = e.tb.ms_to_samples(GAP_MS);
    assert_eq!((guard, gap), (12_000, 14_400));
    let pages: Vec<&Page> = p.scenes.iter().flat_map(|s| s.pages.iter()).collect();
    for (i, c) in cues.iter().enumerate() {
        let caption = full_caption(c);
        assert!(c.start_sample < c.end_sample);
        let page = pages
            .iter()
            .find(|pg| {
                pg.start_frame * 1_600 <= c.start_sample && c.start_sample < pg.end_frame * 1_600
            })
            .expect("cue starts inside a page");
        assert!(
            c.start_sample >= page.start_frame * 1_600 + guard,
            "guard before: {caption}"
        );
        assert!(
            c.end_sample + guard <= page.end_frame * 1_600,
            "guard after: {caption}"
        );
        if let Some(next) = cues.get(i + 1) {
            assert!(
                c.end_sample + gap <= next.start_sample,
                "gap after: {caption}"
            );
        }
        // The larger of the word-rate and character-rate estimates.
        let words = c.spoken.split_whitespace().count() as u64;
        let chars = c.spoken.chars().count() as u64;
        assert_eq!(
            c.end_sample - c.start_sample,
            ((words * 60 * 48_000).div_ceil(WORDS_PER_MINUTE) + CLIP_ALLOWANCE_MS * 48)
                .max((chars * 48_000).div_ceil(CHARS_PER_SECOND))
        );
        // Whole, short sentences only.
        assert!(caption.ends_with(['.', '?', '!']), "{caption}");
        for sentence in caption.split_inclusive(['.', '?', '!', ';']) {
            assert!(
                sentence.split_whitespace().count() <= MAX_SENTENCE_WORDS,
                "too long: {caption}"
            );
        }
        assert!(!caption.contains('{') && !c.spoken.contains('{'));
        assert!(c.spoken.chars().count() <= 500);
        // Attribution: a sourced template names a credited source; a station
        // template names the station.
        assert_eq!(c.template_ids.len(), 1);
        let t = e.catalog.get(&c.template_ids[0]).expect("template exists");
        match t.attribution {
            Attribution::Source => assert!(
                credits()
                    .iter()
                    .any(|cr| caption.contains(&cr.display_name)),
                "unattributed: {caption}"
            ),
            Attribution::Station => assert!(caption.contains(&e.station.name), "{caption}"),
            Attribution::None => {}
        }
        // Negation and uncertainty words survive into the spoken form.
        for w in [
            "not",
            "no",
            "never",
            "unavailable",
            "estimated",
            "may",
            "insufficient",
        ] {
            let has = |s: &str| {
                s.split(|ch: char| !ch.is_alphanumeric())
                    .any(|t| t.eq_ignore_ascii_case(w))
            };
            if has(&caption) {
                assert!(has(&c.spoken), "{w} lost in: {}", c.spoken);
            }
        }
    }
}
