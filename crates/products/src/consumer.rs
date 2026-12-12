//! The consumer advisory page (product-page schema `advisory`). It airs
//! only the advisories the newsroom matched to a reviewed consumer category
//! (`Views::consumer_advisories`), each as its published title, body and
//! action claims. The issuer's own title and identifier never air here.
//! Without a consumer advisory that has a reviewed action, the product
//! takes its catalog fallback.

use station_contracts::publication::{AdvisoryItem, ConsumerAdvisory, Publication, PublishedClaim};
use station_contracts::scene::{ConsumerItem, PageBody};

use crate::limits::LIMITS;
use crate::{Compiler, Draft};

/// The credit ids of `claims`, each once, in order.
fn credit_ids<'c>(claims: impl Iterator<Item = &'c PublishedClaim>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in claims.flat_map(|c| &c.credit_ids) {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// One page item, when the advisory airs in the general view and its
/// title and at least one action claim resolve.
fn item(
    publication: &Publication,
    advisories: &[AdvisoryItem],
    entry: &ConsumerAdvisory,
) -> Option<ConsumerItem> {
    let advisory = advisories
        .iter()
        .find(|a| a.advisory_id == entry.advisory_id)?;
    let resolve = |ids: &[String]| -> Vec<&PublishedClaim> {
        ids.iter().filter_map(|id| publication.claim(id)).collect()
    };
    let title = publication.claim(&entry.title_claim_id)?;
    let body = resolve(&entry.body_claim_ids);
    let actions = resolve(&entry.action_claim_ids);
    if actions.is_empty() {
        return None;
    }
    let shown = std::iter::once(title)
        .chain(body.iter().copied())
        .chain(actions.iter().copied());
    let item = ConsumerItem {
        advisory_id: advisory.advisory_id.clone(),
        title: title.text.clone(),
        body: body.iter().map(|c| c.text.clone()).collect(),
        actions: actions.iter().map(|&c| c.clone()).collect(),
        cve_ids: advisory.cve_ids.clone(),
        published_unix: advisory.published_unix,
        credit_ids: credit_ids(shown),
        issuer_credit_ids: title.credit_ids.clone(),
        display: None,
    };
    Some(item)
}

/// `item` once per screen page: one with each of its display pages, in
/// order, or once with none when no display form fits.
fn paged(
    publication: &Publication,
    advisories: &[AdvisoryItem],
    item: ConsumerItem,
) -> Vec<ConsumerItem> {
    let Some(advisory) = advisories
        .iter()
        .find(|a| a.advisory_id == item.advisory_id)
    else {
        return vec![item];
    };
    let pages = crate::display::consumer(publication, advisory, &item);
    if pages.is_empty() {
        return vec![item];
    }
    // Each page credits only what it draws: the issuer with the title,
    // the library too with the action.
    let action_ids = credit_ids(item.actions.iter());
    pages
        .into_iter()
        .map(|display| {
            let mut credits = item.issuer_credit_ids.clone();
            if display.action.is_some() {
                credits.extend(
                    action_ids
                        .iter()
                        .filter(|id| !credits.contains(id))
                        .cloned()
                        .collect::<Vec<_>>(),
                );
            }
            ConsumerItem {
                credit_ids: credits,
                display: Some(display),
                ..item.clone()
            }
        })
        .collect()
}

impl Compiler<'_> {
    /// Consumer advisories, newest first.
    pub(crate) fn consumer_items(&self) -> Vec<ConsumerItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let advisories: Vec<_> = self.advisory_items().into_iter().map(|(a, _)| a).collect();
        let mut items: Vec<ConsumerItem> = publication
            .views
            .consumer_advisories
            .iter()
            .filter_map(|entry| item(publication, &advisories, entry))
            .collect();
        items.sort_by(|a, b| {
            b.published_unix
                .cmp(&a.published_unix)
                .then(a.advisory_id.cmp(&b.advisory_id))
        });
        crate::sourced::eligible(publication, &items)
    }

    pub(crate) fn consumer_advisories(&self, title: &str) -> Option<Vec<Draft>> {
        // Paged after rotation, so a continuation always follows its first
        // page in the same block.
        let items: Vec<ConsumerItem> = match self.live {
            Some(publication) => {
                let advisories: Vec<_> =
                    self.advisory_items().into_iter().map(|(a, _)| a).collect();
                self.rotated(self.consumer_items())
                    .into_iter()
                    .flat_map(|item| paged(publication, &advisories, item))
                    .collect()
            }
            None => Vec::new(),
        };
        self.list(title, &items, LIMITS.advisories, |items| {
            PageBody::ConsumerAdvisories { items }
        })
    }
}
