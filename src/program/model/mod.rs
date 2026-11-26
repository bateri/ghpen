//! The lists as the person reads them: a pull request's group and the word that says why it is there,
//! the shortest names of the repositories, the dates. Plain Rust values in and out; nothing here knows
//! the page, GitHub's wire or `gh`.

pub mod detail;
pub mod diff;
pub mod groups;
pub mod issue;
pub mod names;
pub mod new;
pub mod note;
pub mod pull;
pub mod time;
