//! The name of the branch of a pull request is text written by others, and the file an agent is handed
//! holds it. It is checked in the way `git check-ref-format --branch` does it before it is written, and
//! the pen gives it to no command (the prompt tells the agent to take the branch with `gh pr checkout`).

/// The longest branch name taken.
const BRANCH_MOST: usize = 200;

/// Whether `name` is a branch name `git` takes (the rules of `git check-ref-format`), and one that
/// is not an option when it is given to a command: the words say what is wrong, or `Ok`.
///
/// # Errors
///
/// What is wrong with the name.
pub fn check_branch(name: &str) -> Result<(), String> {
    let wrong = |why: &str| Err(format!("the branch name is not one git takes: {why}"));
    if name.is_empty() || name.chars().count() > BRANCH_MOST {
        return wrong("it is empty or too long");
    }
    if name.starts_with('-') {
        return wrong("it begins with a dash");
    }
    if name == "@" {
        return wrong("it is @");
    }
    if name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return wrong("it has an empty part");
    }
    if name.ends_with('.') {
        return wrong("it ends with a dot");
    }
    for bad in ["..", "@{"] {
        if name.contains(bad) {
            return wrong(&format!("it has {bad}"));
        }
    }
    if let Some(letter) = name
        .chars()
        .find(|c| c.is_control() || " ~^:?*[\\".contains(*c))
    {
        return wrong(&format!("it has {letter:?}"));
    }
    for part in name.split('/') {
        if part.starts_with('.') || part.ends_with(".lock") {
            return wrong("a part of it begins with a dot or ends with .lock");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_git_refuses_are_refused() {
        for fine in [
            "acm-412",
            "ada/acm-412-add-rate-limiting",
            "a.b",
            "feature/x_y",
            "ünï",
        ] {
            assert_eq!(check_branch(fine), Ok(()), "{fine}");
        }
        for bad in [
            "",
            "-x",
            "--orphan",
            "a..b",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[0]",
            "a\\b",
            "/a",
            "a/",
            "a//b",
            "a.",
            "@",
            "a@{b",
            ".hidden",
            "a/.b",
            "x.lock",
            "a/b.lock",
            "tab\there",
            "line\nbreak",
        ] {
            assert!(check_branch(bad).is_err(), "{bad:?}");
        }
        assert!(check_branch(&"a".repeat(201)).is_err());
    }
}
