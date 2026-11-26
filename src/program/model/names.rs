//! The repositories of a list by the shortest name that is unique in it: `api`, and `acme/api` only
//! where two owners have a repository by that name.

use std::collections::HashMap;

/// The short name of each repository (`owner/name`) given, by the repository.
#[must_use]
pub fn short_names<'a>(repos: impl Iterator<Item = &'a str>) -> HashMap<String, String> {
    let mut owners: HashMap<&str, Vec<&str>> = HashMap::new();
    let repos: Vec<&str> = repos.collect();
    for repo in &repos {
        let name = repo.rsplit('/').next().unwrap_or(repo);
        let entry = owners.entry(name).or_default();
        if !entry.contains(repo) {
            entry.push(repo);
        }
    }
    repos
        .iter()
        .map(|repo| {
            let name = repo.rsplit('/').next().unwrap_or(repo);
            let alone = owners.get(name).is_some_and(|all| all.len() == 1);
            (
                (*repo).to_owned(),
                if alone { name } else { repo }.to_owned(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_is_alone_is_the_repository_without_its_owner() {
        let names = short_names(["acme/api", "acme/web", "acme/api"].into_iter());
        assert_eq!(names["acme/api"], "api");
        assert_eq!(names["acme/web"], "web");
    }

    #[test]
    fn two_owners_of_one_name_keep_their_owners() {
        let names = short_names(["acme/api", "other/api", "acme/web"].into_iter());
        assert_eq!(names["acme/api"], "acme/api");
        assert_eq!(names["other/api"], "other/api");
        assert_eq!(names["acme/web"], "web");
    }
}
