//! What may stand in an argument of a child's command line. GitHub's text and the person's words
//! never do (a query and a body go on stdin); what does is an owner, a repository, a number and an id
//! of a notification, and each is checked here before it is used.

/// A number of a pull request, an issue or a job: digits, no leading zero, and one that fits.
#[must_use]
pub fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    (digits && !text.starts_with('0') && text.len() <= 18)
        .then(|| text.parse().ok())
        .flatten()
}

/// `(owner, name)` of `owner/name`, where both are what GitHub allows (letters, digits, `.`, `_`, `-`),
/// neither is only dots and neither begins with a dash (an option is not made of it).
#[must_use]
pub fn repo(text: &str) -> Option<(&str, &str)> {
    let (owner, name) = text.split_once('/')?;
    let part = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && !part.starts_with('-')
            && !part.bytes().all(|b| b == b'.')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    (part(owner) && part(name)).then_some((owner, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_digits_with_no_leading_zero() {
        assert_eq!(number("231"), Some(231));
        for not in ["", "0", "012", "-1", "1 ", "1e3", "99999999999999999999"] {
            assert_eq!(number(not), None, "{not:?}");
        }
    }

    #[test]
    fn a_repository_is_an_owner_and_a_name_of_what_github_allows() {
        assert_eq!(repo("acme/api"), Some(("acme", "api")));
        assert_eq!(repo("bateri/ghpen-2.x_y"), Some(("bateri", "ghpen-2.x_y")));
        for not in [
            "acme",
            "acme/",
            "/api",
            "acme/api/x",
            "acme/..",
            "../api",
            "acme/a b",
            "acme/a;b",
            "-x/api",
            "acme/-api",
            "acme/$(id)",
            "acme/api\n",
        ] {
            assert_eq!(repo(not), None, "{not:?}");
        }
    }
}
