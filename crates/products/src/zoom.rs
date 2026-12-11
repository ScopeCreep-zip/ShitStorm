//! The radar's zooms (R05 then R07, as The Weather Channel went from the
//! national radar to the local one): after the wide view of outages placed
//! in two or more countries, one page per country, its country outage and
//! the networks placed in it together (docs/08 "Network outages placed by
//! country"). The renderer frames such a page on its one country
//! (`radar_map::zoom_frame`); a wide view of one country zooms in on its
//! own page instead, so no page airs twice. Every zoom airs; none is
//! dropped for time.

use station_contracts::publication::OutageItem;
use station_contracts::scene::PageBody;

use crate::limits::{LIMITS, place};
use crate::{Compiler, Draft};

impl Compiler<'_> {
    /// The country the map marks for `item`: as [`place`] says, for a
    /// network only when the map holds its country, so one in a country
    /// too small for the map is listed with the unplaced networks.
    pub(crate) fn placed<'i>(&self, item: &'i OutageItem) -> Option<&'i str> {
        let code = place(item)?;
        (item.network_country().is_none() || self.presenter.on_map(code)).then_some(code)
    }

    /// One page per country the map marks for `items`, in the order the
    /// wide view lists them, credited to their own sources; none when it
    /// marks fewer than two. A country the map does not hold has nothing
    /// to zoom to.
    pub(crate) fn zooms(&self, title: &str, items: &[OutageItem]) -> Vec<Draft> {
        let mut groups: Vec<(&str, Vec<OutageItem>)> = Vec::new();
        for item in items {
            let Some(code) = self.placed(item).filter(|c| self.presenter.on_map(c)) else {
                continue;
            };
            match groups.iter_mut().find(|(c, _)| *c == code) {
                Some((_, group)) => group.push(item.clone()),
                None => groups.push((code, vec![item.clone()])),
            }
        }
        if groups.len() < 2 {
            return Vec::new();
        }
        groups
            .into_iter()
            .filter_map(|(_, group)| {
                self.list(title, &group, LIMITS.outages, |items| PageBody::Outages {
                    items,
                })
            })
            .flatten()
            .collect()
    }
}
