//! The news view: current headlines as attributed reporting, newest first.

use station_contracts::observation::Payload;
use station_contracts::publication::NewsItem;

use crate::derive::Deriver;
use crate::rules;
use crate::util::{normalize_cves, sanitize, sha256_hex};

impl Deriver<'_> {
    pub(crate) fn news(&mut self) -> Vec<NewsItem> {
        let mut out = Vec::new();
        for story in self.stories(true, |_| rules::NEWS_LIFETIME) {
            if out.len() == rules::MAX_NEWS {
                break;
            }
            let o = story.representative;
            let Payload::News(n) = &o.obs.payload else {
                continue;
            };
            let Some(source) = self.cfg.source(&o.obs.source_id) else {
                continue;
            };
            // A stable id that does not expose the feed's guid (often a URL).
            let id = sha256_hex(
                format!(
                    "{}\u{1f}{}",
                    source.attribution.publisher_group, n.native_id
                )
                .as_bytes(),
            );
            let story_id = format!("story-{}", &id[..16]);
            let Some(credited) = self.story_credit(&format!("news:{story_id}"), &story) else {
                continue;
            };
            out.push(NewsItem {
                story_id,
                title: sanitize(&n.title, rules::MAX_TEXT_CHARS),
                cve_ids: normalize_cves(&n.cves),
                published_unix: Self::dated_time(o),
                credit_ids: credited.ids,
                overflow_credit_ids: credited.overflow,
            });
        }
        out
    }
}
