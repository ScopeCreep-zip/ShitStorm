//! Text pages of official advisories and news headlines: one item a page
//! (the renderer's advisory and news pages draw one), each with its screen
//! form and, when that form shows a CVE's facts, the card's credits.

use station_contracts::publication::{AdvisoryItem, BriefBasis, NewsItem, VulnerabilityCard};
use station_contracts::scene::{PageBody, RejectedPage};

use crate::sourced::{Credits, Sourced, eligible};
use crate::{Compiler, Draft};

impl Compiler<'_> {
    /// The official advisories, newest first, each with the card whose
    /// facts its screen form shows (an advisory of one CVE).
    pub(crate) fn advisory_items(&self) -> Vec<(AdvisoryItem, Option<VulnerabilityCard>)> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.advisories);
        items.sort_by(|a, b| {
            b.published_unix
                .cmp(&a.published_unix)
                .then(a.advisory_id.cmp(&b.advisory_id))
        });
        items
            .into_iter()
            .map(|mut item| {
                let card = match item.cve_ids.as_slice() {
                    [one] => crate::display::card_for(publication, std::slice::from_ref(one)),
                    _ => None,
                };
                let facts =
                    card.and_then(|c| crate::display::advisory_facts(publication, &item, c));
                let card = card.filter(|_| facts.is_some()).cloned();
                item.display = facts.or_else(|| crate::display::advisory(publication, &item));
                (item, card)
            })
            .collect()
    }

    /// One advisory a page (the renderer's advisory page draws one),
    /// credited to its issuer and to the card whose facts it shows.
    pub(crate) fn advisories(&self, title: &str) -> Option<Vec<Draft>> {
        let shown = self.advisory_items();
        let order = self.rotated(shown.iter().map(|(item, _)| item.clone()).collect());
        let drafts: Vec<Draft> = order
            .into_iter()
            .filter_map(|item| {
                let (_, card) = shown
                    .iter()
                    .find(|(i, _)| i.advisory_id == item.advisory_id)?;
                Some(self.with_card(
                    title,
                    PageBody::Advisories {
                        items: vec![item.clone()],
                    },
                    &item,
                    card.as_ref(),
                ))
            })
            .collect();
        (!drafts.is_empty()).then_some(drafts)
    }

    /// A one-item page credited to `item` and, when its screen form shows
    /// them, the facts of `card`. The card's evidence id is left off: the
    /// card itself rotates on the vulnerability pages alone.
    fn with_card<T: Sourced>(
        &self,
        title: &str,
        body: PageBody,
        item: &T,
        card: Option<&VulnerabilityCard>,
    ) -> Draft {
        let mut credits = Credits::default();
        if let Some(publication) = self.live {
            credits.add(publication, item);
            if let Some(card) = card {
                credits.add_ids(publication, &card.credit_ids, &[]);
            }
        }
        Draft::sourced(title, body, credits)
    }

    /// The headlines, newest first, each with the card whose facts its
    /// screen form shows (a structured brief's CVE).
    pub(crate) fn news_items(&self) -> Vec<(NewsItem, Option<VulnerabilityCard>)> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.news);
        items.sort_by(|a, b| {
            b.published_unix
                .cmp(&a.published_unix)
                .then(a.story_id.cmp(&b.story_id))
        });
        items
            .into_iter()
            .map(|mut item| {
                let structured = publication
                    .views
                    .briefs
                    .iter()
                    .any(|b| b.brief_id == item.story_id && b.basis == BriefBasis::Structured);
                let card = structured
                    .then(|| crate::display::card_for(publication, &item.cve_ids))
                    .flatten()
                    .cloned();
                if let Some((kicker, display)) =
                    crate::display::news(publication, &item, card.as_ref())
                {
                    item.kicker = Some(kicker);
                    item.display = Some(display);
                    item.product = card.as_ref().and_then(VulnerabilityCard::product_label);
                }
                (item, card)
            })
            .collect()
    }

    /// One headline a page (the renderer's news page draws one), credited
    /// to its outlets and to the card whose facts it shows. A story with no
    /// screen form is refused by name, never aired without its headline.
    pub(crate) fn headlines(&mut self, title: &str) -> Option<Vec<Draft>> {
        let mut shown = Vec::new();
        for (item, card) in self.news_items() {
            if item.display.is_some() {
                shown.push((item, card));
            } else {
                self.rejected.push(RejectedPage {
                    product_id: "news".into(),
                    title: title.into(),
                    evidence_ids: vec![item.evidence_id()],
                    reasons: vec![format!(
                        "headline does not fit {} lines of {} characters: {}",
                        crate::display::ITEM_TITLE_LINES,
                        crate::display::LINE_CHARS,
                        item.title
                    )],
                });
            }
        }
        let order = self.rotated(shown.iter().map(|(item, _)| item.clone()).collect());
        let drafts: Vec<Draft> = order
            .into_iter()
            .filter_map(|item| {
                let (_, card) = shown.iter().find(|(i, _)| i.story_id == item.story_id)?;
                Some(self.with_card(
                    title,
                    PageBody::News {
                        items: vec![item.clone()],
                    },
                    &item,
                    card.as_ref(),
                ))
            })
            .collect();
        (!drafts.is_empty()).then_some(drafts)
    }
}
