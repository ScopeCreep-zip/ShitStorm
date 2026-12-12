//! The impact line of a vulnerability detail page: the weakness class CISA
//! names in a KEV entry's `vulnerabilityName` ("JetBrains TeamCity
//! Authorization Bypass Through User-Controlled Key Vulnerability"), in a
//! reviewed short form ("AUTHORIZATION BYPASS"), the way
//! `rules::KEV_ACTION_SCREEN` shows actions. A class the table does not
//! hold gets no line; nothing is cut from the name.

/// Class phrases as CISA writes them, lower case, the more specific first,
/// and the screen line each is shown as (at most 32 characters).
const KEV_IMPACT_SCREEN: [(&str, &str); 30] = [
    (
        "authorization bypass through user-controlled key",
        "AUTHORIZATION BYPASS",
    ),
    (
        "improper neutralization of directives in dynamically evaluated code",
        "EVAL INJECTION",
    ),
    (
        "improper neutralization of input during web page generation",
        "CROSS-SITE SCRIPTING",
    ),
    (
        "improper neutralization of special elements used in an os command",
        "OS COMMAND INJECTION",
    ),
    (
        "improper neutralization of special elements used in an sql command",
        "SQL INJECTION",
    ),
    (
        "improper limitation of a pathname to a restricted directory",
        "PATH TRAVERSAL",
    ),
    (
        "incorrect permission assignment for critical resource",
        "INCORRECT PERMISSIONS",
    ),
    (
        "improper verification of cryptographic signature",
        "SIGNATURE NOT VERIFIED",
    ),
    (
        "missing authentication for critical function",
        "MISSING AUTHENTICATION",
    ),
    (
        "unrestricted upload of file with dangerous type",
        "UNRESTRICTED FILE UPLOAD",
    ),
    (
        "deserialization of untrusted data",
        "UNSAFE DESERIALIZATION",
    ),
    ("use of hard-coded credentials", "HARD-CODED CREDENTIALS"),
    ("server-side request forgery", "SERVER-SIDE REQUEST FORGERY"),
    ("cross-site request forgery", "CROSS-SITE REQUEST FORGERY"),
    ("os command injection", "OS COMMAND INJECTION"),
    ("sql injection", "SQL INJECTION"),
    ("code injection", "CODE INJECTION"),
    ("command injection", "COMMAND INJECTION"),
    ("authentication bypass", "AUTHENTICATION BYPASS"),
    ("improper authentication", "IMPROPER AUTHENTICATION"),
    ("incorrect authorization", "INCORRECT AUTHORIZATION"),
    ("improper input validation", "IMPROPER INPUT VALIDATION"),
    ("improper privilege management", "PRIVILEGE MANAGEMENT FLAW"),
    ("heap-based buffer overflow", "HEAP BUFFER OVERFLOW"),
    ("stack-based buffer overflow", "STACK BUFFER OVERFLOW"),
    ("out-of-bounds write", "OUT-OF-BOUNDS WRITE"),
    ("out-of-bounds read", "OUT-OF-BOUNDS READ"),
    ("use-after-free", "USE AFTER FREE"),
    ("type confusion", "TYPE CONFUSION"),
    ("race condition", "RACE CONDITION"),
];

/// The screen line of the weakness class `name` states; `None` for a
/// class the table does not hold.
pub fn kev_impact_screen(name: &str) -> Option<String> {
    let name = name.to_lowercase();
    KEV_IMPACT_SCREEN
        .iter()
        .find(|(class, _)| name.contains(class))
        .map(|(_, screen)| (*screen).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_class_is_shown_short_or_not_at_all() {
        // Live revision 2034 names.
        assert_eq!(
            kev_impact_screen(
                "JetBrains TeamCity Authorization Bypass Through User-Controlled Key Vulnerability"
            )
            .as_deref(),
            Some("AUTHORIZATION BYPASS")
        );
        assert_eq!(
            kev_impact_screen(
                "F5 BIG-IP APM Improper Neutralization of Directives in Dynamically Evaluated Code ('Eval Injection') Vulnerability"
            )
            .as_deref(),
            Some("EVAL INJECTION")
        );
        assert_eq!(
            kev_impact_screen("Linux Kernel BPF Reuseport Race Condition Vulnerability").as_deref(),
            Some("RACE CONDITION")
        );
        assert_eq!(
            kev_impact_screen("Example Product Unspecified Vulnerability"),
            None
        );
        assert!(
            KEV_IMPACT_SCREEN
                .iter()
                .all(|(class, screen)| screen.chars().count() <= 32
                    && *class == class.to_lowercase())
        );
    }
}
