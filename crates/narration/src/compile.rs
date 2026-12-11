//! The narration compiler: `BlockPlan` pages in, scheduled `SpeechCue`s out.
//!
//! The model is the period one (WeatherSTAR narration and Vocal Local): each
//! product opens with a short station introduction, then a few concise
//! sentences read the typed values; not every row on screen is spoken, and
//! music fills the rest of the page. Sentences come from the catalog with
//! slots filled from typed fields, and are placed on the block's sample
//! timeline inside the page, with a guard before and after and a gap
//! between them. A sentence lasts the longer of its estimated speech and
//! the time its caption parts need to be read (`caption`); a sentence that
//! does not fit is dropped whole, never shortened or sped up.
//!
//! Dropping order when a page is over budget (time, or more than
//! `MAX_VALUE_SENTENCES`): supporting details (last first), then a shorter
//! approved form of a lead sentence (for time), after the forecast opener
//! (for time), then lead sentences (last
//! first) down to one, then the intro, then the last lead. A supporting sentence never airs without
//! the leads before it, so a continuation ("A threat watch is in effect
//! for developers.") always follows the attributed lead it continues.

mod conditions;
mod history;
mod items;
mod records;
mod schedule;

pub use schedule::{compile_speech, compile_speech_with_credits, page_speech_samples};

use station_contracts::publication::{Credit, Scope};
use station_contracts::scene::{Page, PageBody, Scene};

use crate::caption::{self, CaptionFit};
use crate::catalog::Catalog;
use crate::format::{self, Slot};
use crate::lexicon::Lexicon;
pub use crate::timebase::{
    CHARS_PER_SECOND, CLIP_ALLOWANCE_MS, Station, Timebase, WORDS_PER_MINUTE,
};
use crate::vocabulary::Claim;

/// Silence kept before the first and after the last sentence of a page
/// (`layouts.json` `rules.caption_guard_samples`, 12,000 at 48 kHz).
pub const GUARD_MS: u64 = 250;
/// Frames at the start of every page in which nothing is said: the
/// 15-frame wipe (`motion.wipe.frames`), during which facts and credits
/// swap ("no speech during transition", 04:137). Cut pages keep the same
/// quiet lead so a page's speech never depends on its motion.
pub const TRANSITION_FRAMES: u64 = 15;
/// Silence between sentences.
pub const GAP_MS: u64 = 300;
/// Bound on one sentence, matching the speech worker's text bound.
pub const MAX_SENTENCE_CHARS: usize = 500;
/// Longest sentence spoken, in caption words (a CVE id is one word).
pub const MAX_SENTENCE_WORDS: usize = 25;
/// Most lead and supporting sentences on one page, besides the intro and
/// the forecast opener.
pub const MAX_VALUE_SENTENCES: usize = 5;

const NAME_CHARS: usize = 80;
const HEADLINE_CHARS: usize = 200;
const STATEMENT_CHARS: usize = 240;
const TIP_CHARS: usize = 400;
/// At most this many source names are read in one sentence; the rest are
/// named in the sentences after it, never counted or left as "others"
/// (docs/08 "Names, not counts").
const MAX_SPOKEN_SOURCES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Intro,
    /// The forecast opener naming the page's sources: outside the sentence
    /// cap, and dropped for time after the supporting
    /// details, before any lead.
    Opener,
    Supporting,
    Lead,
}

#[derive(Debug, Clone)]
struct Sentence {
    template_id: String,
    caption: String,
    /// The caption as band-sized parts, in order.
    parts: Vec<String>,
    spoken: String,
    /// Scheduled length: the longer of the speech estimate and the time
    /// needed to read every caption part.
    samples: u64,
}

/// One schedulable sentence with its approved alternatives (preferred first).
#[derive(Debug, Clone)]
struct Unit {
    class: Class,
    variants: Vec<Sentence>,
    chosen: usize,
}

impl Unit {
    fn sentence(&self) -> &Sentence {
        &self.variants[self.chosen]
    }
}

/// Source names for one attribution, display and spoken forms in step.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sources {
    display: Vec<String>,
    spoken: Vec<String>,
}

/// `a`, `a and b`, `a, b and c` (or `or`).
fn join_list(names: &[String], conjunction: &str) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [init @ .., last] => format!("{} {conjunction} {last}", init.join(", ")),
    }
}

impl Sources {
    fn build(pairs: Vec<(String, String)>, lexicon: &Lexicon) -> Option<Self> {
        let mut display = Vec::new();
        let mut spoken = Vec::new();
        for (d, s) in pairs {
            let d = format::clean_text(&d, NAME_CHARS)?;
            let s = format::clean_text(&s, NAME_CHARS)?;
            if !display.contains(&d) {
                display.push(d);
                spoken.push(lexicon.apply(&s));
            }
        }
        (!display.is_empty()).then_some(Sources { display, spoken })
    }

    /// Every name, in one list.
    fn slot(&self) -> Slot {
        Slot {
            display: join_list(&self.display, "and"),
            spoken: join_list(&self.spoken, "and"),
        }
    }

    /// Every name, `MAX_SPOKEN_SOURCES` to a sentence.
    fn slots(&self) -> Vec<Slot> {
        self.display
            .chunks(MAX_SPOKEN_SOURCES)
            .zip(self.spoken.chunks(MAX_SPOKEN_SOURCES))
            .map(|(display, spoken)| Slot {
                display: join_list(display, "and"),
                spoken: join_list(spoken, "and"),
            })
            .collect()
    }

    fn is_only(&self, name: &str) -> bool {
        self.display.len() == 1
            && (self.display[0].eq_ignore_ascii_case(name)
                || self.spoken[0].eq_ignore_ascii_case(name))
    }
}

struct Ctx<'a> {
    catalog: &'a Catalog,
    lexicon: &'a Lexicon,
    tb: Timebase,
    station: Option<Slot>,
    credits: Option<&'a [Credit]>,
    year: u32,
    /// The page's day (days since the epoch, UTC): a deadline before it
    /// is said as passed.
    today: i64,
    units: Vec<Unit>,
    fit: &'a mut dyn CaptionFit,
}

type Fill<'s> = (&'s str, Vec<(&'s str, Slot)>);

/// Words of the longest sentence in `text` (a reviewed tip may hold two);
/// a semicolon ends a sentence's count, an abbreviation's stop does not.
fn longest_sentence_words(text: &str) -> usize {
    let (mut longest, mut run) = (0, 0);
    for word in text.split_whitespace() {
        run += 1;
        longest = longest.max(run);
        if word.ends_with(';') || station_contracts::sentence::ends_sentence(word) {
            run = 0;
        }
    }
    longest
}

impl Ctx<'_> {
    fn text(&self, s: &str, max: usize) -> Option<Slot> {
        let display = format::clean_text(s, max)?;
        let spoken = self.lexicon.apply(&display);
        Some(Slot { display, spoken })
    }

    /// Text that ends a sentence in its template: a trailing full stop is
    /// removed so the template's own punctuation closes it.
    fn closing_text(&self, s: &str, max: usize) -> Option<Slot> {
        let cleaned = format::clean_text(s, max)?;
        self.text(cleaned.trim_end_matches('.').trim_end(), max)
    }

    fn date(&self, s: &str) -> Option<Slot> {
        format::date(s, self.year)
    }

    /// A deadline's date and the template for it: `id` while the day is
    /// today or ahead, `id_passed` once it is behind (never "overdue").
    fn deadline(&self, s: &str, id: &str) -> Option<(Slot, String)> {
        let passed = format::day_number(s)? < self.today;
        let id = if passed {
            format!("{id}_passed")
        } else {
            id.to_string()
        };
        Some((self.date(s)?, id))
    }

    fn render(&mut self, id: &str, slots: &[(&str, Slot)]) -> Option<Sentence> {
        let tpl = self.catalog.get(id)?;
        let mut refs: Vec<(&str, &Slot)> = slots.iter().map(|(n, s)| (*n, s)).collect();
        if let Some(st) = &self.station {
            refs.push(("station", st));
        }
        // A slot the template does not declare is a compiler bug, not data.
        debug_assert!(
            slots.iter().all(|(n, _)| tpl.fields.iter().any(|f| f == n)),
            "{id}"
        );
        let (caption, spoken) = tpl.render(self.lexicon, &refs)?;
        if caption.chars().count() > MAX_SENTENCE_CHARS
            || spoken.chars().count() > MAX_SENTENCE_CHARS
            || longest_sentence_words(&caption) > MAX_SENTENCE_WORDS
        {
            return None;
        }
        let speech = self.tb.estimate_samples(&spoken);
        if speech == 0 {
            return None;
        }
        let parts = caption::split(&caption, &mut *self.fit);
        let samples = speech.max(caption::total_reading_samples(&parts, &self.tb));
        Some(Sentence {
            template_id: id.to_string(),
            caption,
            parts,
            spoken,
            samples,
        })
    }

    /// Add a sentence, given as alternatives in order of preference.
    /// Returns whether anything could be said. A sentence already on the
    /// page is not said twice.
    fn say(&mut self, class: Class, alternatives: &[Fill<'_>]) -> bool {
        // The preferred form airs whenever it fits the page, even when its
        // caption needs two parts: a shorter form would drop attribution or
        // detail.
        // A sentence the on-air guard refuses (a raw vector, a count where
        // names fit) is not said.
        let variants: Vec<Sentence> = alternatives
            .iter()
            .filter_map(|(id, slots)| self.render(id, slots))
            .filter(|s| station_contracts::on_air::refusal(&s.caption).is_none())
            .collect();
        let Some(first) = variants.first() else {
            return false;
        };
        if self
            .units
            .iter()
            .any(|u| u.sentence().caption == first.caption)
        {
            return true;
        }
        self.units.push(Unit {
            class,
            variants,
            chosen: 0,
        });
        true
    }

    /// The page's opener, naming every source behind its lines: the first
    /// names in `conditions.forecast_sources`, the rest in whole sentences
    /// of their own.
    fn say_sources(&mut self, sources: &Sources) {
        for (n, slot) in sources.slots().into_iter().enumerate() {
            let id = if n == 0 {
                "conditions.forecast_sources"
            } else {
                "conditions.forecast_sources_also"
            };
            self.say_one(Class::Opener, id, vec![("sources", slot)]);
        }
    }

    fn say_one(&mut self, class: Class, id: &str, slots: Vec<(&str, Slot)>) -> bool {
        self.say(class, &[(id, slots)])
    }

    fn has_lead(&self) -> bool {
        self.units.iter().any(|u| u.class == Class::Lead)
    }

    fn named(&self, credit: &Credit) -> (String, String) {
        let article = self.catalog.vocabulary.takes_article(&credit.source_id);
        let with = |name: &str| {
            if article {
                format!("the {name}")
            } else {
                name.to_string()
            }
        };
        (with(&credit.display_name), with(&credit.spoken_name))
    }

    /// The sources supporting one item. With the publication's credit table
    /// every credit id must resolve. Without it, a page that credits exactly
    /// one source is unambiguous; anything else is not attributed per item.
    fn item_sources(&self, page: &Page, credit_ids: &[String]) -> Option<Sources> {
        match self.credits {
            Some(table) => {
                let mut pairs = Vec::new();
                for id in credit_ids {
                    let c = table.iter().find(|c| &c.id == id)?;
                    pairs.push(self.named(c));
                }
                Sources::build(pairs, self.lexicon)
            }
            None if page.credits.len() == 1 && page.spoken_credits.len() == 1 => Sources::build(
                vec![(page.credits[0].clone(), page.spoken_credits[0].clone())],
                self.lexicon,
            ),
            None => None,
        }
    }

    /// The item's credits that support `claim`, by registry source (see
    /// `Vocabulary`). Every credit id must resolve. A claim that needs one
    /// named source (`single`) and finds two is ambiguous and unspoken.
    /// Without the credit table the source of a field cannot be known.
    fn claim_sources(
        &self,
        credit_ids: &[&[String]],
        claim: Claim,
        single: bool,
    ) -> Option<Sources> {
        let table = self.credits?;
        let mut pairs = Vec::new();
        for id in credit_ids.iter().flat_map(|ids| ids.iter()) {
            let c = table.iter().find(|c| &c.id == id)?;
            if self.catalog.vocabulary.supports(claim, &c.source_id) {
                pairs.push(self.named(c));
            }
        }
        let sources = Sources::build(pairs, self.lexicon)?;
        (!single || sources.display.len() == 1).then_some(sources)
    }

    /// The item's credits that support none of `claims`: the issuer of an
    /// advisory whose other credits back only its deadline.
    fn other_sources(&self, credit_ids: &[String], claims: &[Claim]) -> Option<Sources> {
        let table = self.credits?;
        let mut pairs = Vec::new();
        for id in credit_ids {
            let c = table.iter().find(|c| &c.id == id)?;
            if !claims
                .iter()
                .any(|cl| self.catalog.vocabulary.supports(*cl, &c.source_id))
            {
                pairs.push(self.named(c));
            }
        }
        Sources::build(pairs, self.lexicon)
    }
}

/// Audience scopes as one list ("consumers, developers and internet
/// infrastructure"), joined with `conjunction`.
fn scope_list(scopes: &[Scope], conjunction: &str) -> Slot {
    let names: Vec<String> = scopes
        .iter()
        .map(|s| crate::forecast::audience(*s).to_string())
        .collect();
    let s = join_list(&names, conjunction);
    Slot {
        display: s.clone(),
        spoken: s,
    }
}

/// The station introduction on a page, if it gets one: the product's own on
/// its first page when showing live content (a leading Local Forecast page
/// and every Extended Forecast page have their own); inside Security on
/// the 8s, one per part.
fn intro_id(scene: &Scene, index: usize) -> Option<String> {
    let page = &scene.pages[index];
    match &page.body {
        PageBody::Bulletin { .. } => return Some("bulletin.intro".into()),
        PageBody::Correction { .. } => return Some("correction.intro".into()),
        PageBody::SourceStatus { .. } => return None,
        _ if scene.fallback.is_some() && scene.product_id != "briefing" => return None,
        _ => {}
    }
    if scene.product_id == "briefing" {
        let earlier_conditions = scene.pages[..index]
            .iter()
            .any(|p| matches!(p.body, PageBody::Conditions { .. }));
        return match &page.body {
            PageBody::Ident { .. } => Some("briefing.intro"),
            PageBody::Recap { .. } => Some("briefing.recap"),
            PageBody::Conditions { .. } if earlier_conditions => Some("briefing.recap"),
            PageBody::Conditions { .. } | PageBody::LocalForecast { .. } => {
                Some("briefing.conditions")
            }
            PageBody::Vulnerabilities { .. } => Some("briefing.vulnerabilities"),
            PageBody::Advisories { .. } => Some("briefing.advisories"),
            _ => None,
        }
        .map(str::to_string);
    }
    // Forecast pages have their own introduction (docs/08 "Extended
    // Forecast narration").
    match &page.body {
        // The history feature's pages introduce their period instead
        // (`history::history_units`).
        PageBody::Ident { .. } | PageBody::History { .. } => None,
        PageBody::LocalForecast { .. } if index == 0 => Some("conditions.local_forecast".into()),
        PageBody::ExtendedForecast { .. } => Some("patch.extended_forecast".into()),
        _ if index == 0 => Some(format!("{}.intro", scene.product_id)),
        _ => None,
    }
}

fn page_units(ctx: &mut Ctx<'_>, scene: &Scene, index: usize) {
    let page = &scene.pages[index];
    if let Some(id) = intro_id(scene, index) {
        ctx.say_one(Class::Intro, &id, vec![]);
    }
    match &page.body {
        PageBody::Ident { tagline } => {
            if scene.product_id == "briefing" {
                return;
            }
            let mut alts: Vec<Fill<'_>> = Vec::new();
            if scene.product_id != "continuity"
                && let Some(t) = ctx.text(tagline, 120)
            {
                alts.push(("station-id.ident", vec![("tagline", t)]));
            }
            alts.push(("continuity.ident", vec![]));
            ctx.say(Class::Lead, &alts);
        }
        PageBody::Conditions { rows } if scene.product_id == "feature" => {
            conditions::strategic_units(ctx, rows);
        }
        PageBody::Conditions { rows } => conditions::conditions_units(ctx, page, rows),
        PageBody::Incidents { items } => records::incidents_units(ctx, page, items),
        PageBody::Outages { items } => records::outage_units(ctx, page, &scene.product_id, items),
        PageBody::Vulnerabilities { cards } => {
            items::vulnerabilities_units(ctx, scene, page, cards);
        }
        // In Security on the 8s a patch page is the defensive-action part.
        PageBody::Patches { items } if scene.product_id == "briefing" => {
            items::action_units(ctx, items);
        }
        PageBody::Patches { items } => items::patches_units(ctx, scene, items),
        PageBody::Advisories { items } => records::advisories_units(ctx, page, items),
        PageBody::ConsumerAdvisories { items } => records::consumer_units(ctx, page, items),
        PageBody::News { items } => records::news_units(ctx, page, items),
        PageBody::Media { items } => records::media_units(ctx, page, items),
        PageBody::Trend { trend } => records::trend_units(ctx, page, trend),
        PageBody::History { page: h } => history::history_units(ctx, scene, index, h),
        PageBody::Tip { text, .. } => {
            // Reviewed local guidance is spoken whole or not at all.
            if let Some(t) = ctx.text(text, TIP_CHARS) {
                ctx.say_one(Class::Lead, "education.tip", vec![("text", t)]);
            }
        }
        PageBody::UpNext { entries } => records::up_next_units(ctx, index, entries),
        PageBody::SourceStatus {
            product_title,
            sources,
        } => records::source_status_units(ctx, &scene.product_id, product_title, sources),
        PageBody::Bulletin { item } => records::bulletin_units(ctx, page, item),
        PageBody::Correction { item } => records::correction_units(ctx, page, item),
        // The page opens with the station's forecast and the sources behind
        // its lines, as its credits band shows them; short of time it goes
        // before any line does. A page resting on no source has none. The
        // lines are said as shown; the first leads, so dropping for time
        // removes later lines first.
        PageBody::LocalForecast { forecast } => {
            // The banner is said on the first page that shows it, before
            // the lines under it.
            let banner = forecast.alert.as_ref().filter(|_| {
                !scene.pages[..index].iter().any(|p| {
                    matches!(&p.body, PageBody::LocalForecast { forecast } if forecast.alert.is_some())
                })
            });
            let lines: Vec<_> = forecast.periods.iter().flat_map(|p| &p.lines).collect();
            let mut ids: Vec<String> = Vec::new();
            let banner_ids = banner.iter().flat_map(|a| &a.credit_ids);
            for id in banner_ids.chain(lines.iter().flat_map(|l| &l.credit_ids)) {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
            if !ids.is_empty()
                && let Some(sources) = ctx.item_sources(page, &ids)
            {
                ctx.say_sources(&sources);
            }
            let texts = banner.map(|a| &a.text).into_iter();
            for (n, text) in texts.chain(lines.iter().map(|l| &l.text)).enumerate() {
                if let Some(t) = ctx.text(text, MAX_SENTENCE_CHARS) {
                    let class = if n == 0 {
                        Class::Lead
                    } else {
                        Class::Supporting
                    };
                    ctx.say_one(class, "conditions.forecast_line", vec![("text", t)]);
                }
            }
        }
        // The three day panels are on screen; only their introduction
        // ("Now, the extended forecast.") is said.
        PageBody::ExtendedForecast { .. } => {}
        // The recap restates the conditions and the defensive action; the
        // vulnerability line is on screen only, so the part fits 15 s.
        PageBody::Recap {
            conditions, action, ..
        } => {
            conditions::conditions_units(ctx, page, conditions);
            if let Some(action) = action {
                items::action_units(ctx, std::slice::from_ref(&**action));
            }
        }
    }
}

fn total(units: &[Unit], gap: u64) -> u64 {
    let speech: u64 = units.iter().map(|u| u.sentence().samples).sum();
    speech + gap * units.len().saturating_sub(1) as u64
}

fn values(units: &[Unit]) -> usize {
    units
        .iter()
        .filter(|u| matches!(u.class, Class::Lead | Class::Supporting))
        .count()
}

/// Reduce `units` until they fit `budget` samples and the sentence cap.
fn fit(units: &mut Vec<Unit>, budget: u64, gap: u64) {
    let last = |units: &[Unit], class: Class| units.iter().rposition(|u| u.class == class);
    loop {
        let over_time = total(units, gap) > budget;
        if units.is_empty() || !(over_time || values(units) > MAX_VALUE_SENTENCES) {
            break;
        }
        if let Some(i) = last(units, Class::Supporting) {
            units.remove(i);
            continue;
        }
        if over_time && let Some(i) = last(units, Class::Opener) {
            units.remove(i);
            continue;
        }
        let shorter = units.iter().rposition(|u| {
            u.variants
                .get(u.chosen + 1)
                .is_some_and(|v| v.samples < u.sentence().samples)
        });
        if over_time && let Some(i) = shorter {
            units[i].chosen += 1;
            continue;
        }
        let leads = units.iter().filter(|u| u.class == Class::Lead).count();
        let drop = match (leads, last(units, Class::Intro)) {
            (2.., _) | (_, None) => last(units, Class::Lead),
            (_, intro) => intro,
        };
        match drop {
            Some(i) => {
                units.remove(i);
            }
            None => units.clear(),
        }
    }
    // With no lead fact left, only the product introduction is said: a
    // detail with nothing to qualify says nothing.
    if !units.iter().any(|u| u.class == Class::Lead) {
        units.retain(|u| u.class == Class::Intro);
    }
}
