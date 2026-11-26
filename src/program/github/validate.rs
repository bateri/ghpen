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
}
