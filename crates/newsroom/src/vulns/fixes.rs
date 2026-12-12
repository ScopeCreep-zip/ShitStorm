//! Fix statements: a published vulnerability record (a GHSA's first patched
//! versions) or a vendor record naming the version that fixes an affected
//! product. Observation schema version 2 has no "no fix available" field, so
//! the absence of a fixed version establishes nothing.

use station_contracts::observation::{Affected, Payload, RecordState};

use crate::resolver::vulnerability_cves;
use crate::store::StoredObservation;
use crate::util::normalize_cves;

pub(crate) struct FixStatement<'a> {
    pub advisory_id: &'a str,
    pub cves: Vec<String>,
    pub affected: &'a [Affected],
}

impl FixStatement<'_> {
    pub fn states_fix(&self) -> bool {
        self.affected.iter().any(|a| a.fixed_version.is_some())
    }
}

/// The fix statement an observation makes, if it is one. Rejected and
/// withdrawn records state nothing.
pub(crate) fn fix_statement(o: &StoredObservation) -> Option<FixStatement<'_>> {
    match &o.obs.payload {
        Payload::Vulnerability(v) if v.state == RecordState::Published => Some(FixStatement {
            advisory_id: &v.id,
            cves: vulnerability_cves(v),
            affected: &v.affected,
        }),
        Payload::Vendor(v) => Some(FixStatement {
            advisory_id: &v.advisory_id,
            cves: normalize_cves(&v.cves),
            affected: &v.affected,
        }),
        _ => None,
    }
}

/// The name a patch item gives the party that ships the fix: the vendor, or
/// the package ecosystem for a package advisory.
pub(crate) fn shipper(a: &Affected) -> Option<&str> {
    a.vendor.as_deref().or(a.ecosystem.as_deref())
}
