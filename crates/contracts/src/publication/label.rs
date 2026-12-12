//! How a vendor and product read together on air.

use super::VulnerabilityCard;

/// Whether `text` begins with `prefix` as whole words (ASCII
/// case-insensitive): "Acronis Backup" begins with "Acronis", "Pingdom"
/// does not begin with "Ping".
fn starts_with_words(text: &str, prefix: &str) -> bool {
    let (text, prefix) = (text.trim(), prefix.trim());
    !prefix.is_empty()
        && text.len() >= prefix.len()
        && text.is_char_boundary(prefix.len())
        && text[..prefix.len()].eq_ignore_ascii_case(prefix)
        && text[prefix.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric())
}

/// Vendor and product as one name, the vendor said once: "Microsoft"
/// and "Exchange Server" read "Microsoft Exchange Server", "Acronis" and
/// "Acronis Backup" read "Acronis Backup". Names keep their published
/// spelling. `None` when neither is stated.
#[must_use]
pub fn vendor_product(vendor: Option<&str>, product: Option<&str>) -> Option<String> {
    let vendor = vendor.map(str::trim).filter(|v| !v.is_empty());
    let product = product.map(str::trim).filter(|p| !p.is_empty());
    match (vendor, product) {
        (Some(v), Some(p)) if starts_with_words(p, v) => Some(p.to_string()),
        (Some(v), Some(p)) => Some(format!("{v} {p}")),
        (Some(one), None) | (None, Some(one)) => Some(one.to_string()),
        (None, None) => None,
    }
}

impl VulnerabilityCard {
    /// The card's vendor and product as one name (`vendor_product`).
    #[must_use]
    pub fn product_label(&self) -> Option<String> {
        vendor_product(self.vendor.as_deref(), self.product.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_product_that_repeats_its_vendor_names_it_once() {
        let pair = |v, p| vendor_product(Some(v), Some(p));
        assert_eq!(
            pair("Acronis", "Acronis Backup").as_deref(),
            Some("Acronis Backup")
        );
        assert_eq!(
            pair("acronis", "Acronis Backup").as_deref(),
            Some("Acronis Backup")
        );
        assert_eq!(
            pair("Microsoft", "Exchange Server").as_deref(),
            Some("Microsoft Exchange Server")
        );
        assert_eq!(pair("Ping", "Pingdom").as_deref(), Some("Ping Pingdom"));
        assert_eq!(pair("Apple", "Apple").as_deref(), Some("Apple"));
        assert_eq!(
            vendor_product(None, Some(" Kernel ")).as_deref(),
            Some("Kernel")
        );
        assert_eq!(
            vendor_product(Some("Linux"), Some("")).as_deref(),
            Some("Linux")
        );
        assert_eq!(vendor_product(None, None), None);
    }
}
