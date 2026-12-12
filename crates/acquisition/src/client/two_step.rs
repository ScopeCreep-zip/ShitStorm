//! A two-step fetch: the discovery document a source's `url` names, then
//! the one asset it points to (`crate::discovery`).

use std::time::Instant;

use super::{
    Conditional, FailureKind, FetchError, FetchOutcome, FetchRequest, HttpClient, Validators,
    check_content_type, drain,
};
use crate::config::{BodyClass, Discovery};
use crate::url::HttpsUrl;

impl HttpClient {
    pub(super) fn fetch_discovered(
        &self,
        request: &FetchRequest<'_>,
        discovery: &Discovery,
        start: HttpsUrl,
        conditional: &Conditional<'_>,
    ) -> Result<FetchOutcome, FetchError> {
        let source = request.source;
        // Step 1: the discovery document, under the small budget, with the
        // validators and the credential.
        let deadline = Instant::now() + self.budgets.total_timeout(BodyClass::Small);
        let document_type = discovery.document_type();
        let (response, _) = self.get(
            source,
            start,
            document_type,
            conditional,
            request.credential,
            deadline,
        )?;
        if response.status().as_u16() == 304 {
            return Ok(FetchOutcome::NotModified);
        }
        let validators = Validators::from(response.headers());
        check_content_type(response.headers(), &[document_type.to_string()])?;
        let mut document = Vec::new();
        drain(
            response,
            self.budgets.compressed_max(BodyClass::Small),
            self.budgets.expanded_max(BodyClass::Small),
            deadline,
            &mut document,
        )?;
        let asset = crate::discovery::discover_asset(source, discovery, &document)?;

        // Step 2: the asset, unconditionally, under the source's own budget.
        // The discovered URL is held to the redirect policy.
        let accept = source.accept.join(", ");
        let deadline = Instant::now() + self.budgets.total_timeout(source.body_class);
        let (response, url) = match self.get(
            source,
            asset.url.clone(),
            &accept,
            &Conditional::NONE,
            request.credential,
            deadline,
        ) {
            Err(e) if e.status == Some(404) => return Ok(FetchOutcome::AssetPending),
            other => other?,
        };
        if response.status().as_u16() == 304 {
            return Err(FetchError::new(
                FailureKind::HttpStatus,
                "unsolicited 304 for the asset",
            ));
        }
        let fetched = self.store(
            source,
            response,
            &url,
            validators,
            request.tmp_dir,
            deadline,
        )?;
        asset.check(&fetched)?;
        Ok(FetchOutcome::Fetched(fetched))
    }
}
