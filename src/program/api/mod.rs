//! Everything the page talks to the program about: the calls and the topic of `docs/calls.md`. It
//! knows the page; `github/`, `model/`, `state/`, `work/` and `text/` do not, and what the page is told
//! is made here from what they hold. This is the one place a message of the page's is made.
//!
//! A call's params are read before it runs (what does not fit is `bad-params`, and the work never
//! runs). A call that panics is `internal`, by pencere.

mod detail;
mod lists;
mod new;
mod params;
mod session;
mod work;
mod write;

use std::sync::Arc;

use pencere::{Call, Options, ViewError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::session::{Session, Unread};

/// What a call could not do.
#[derive(Debug)]
enum Failure {
    /// The params are not what the call takes.
    BadParams(String),
    /// Nothing can be done from here: bateri is not there.
    Unavailable(String),
    /// A write whose answer was lost: GitHub may have it. The page does not send it again.
    Lost(String),
    /// GitHub says the pull request, issue or discussion asked for is not there (any more).
    Gone(String),
}

impl From<Failure> for ViewError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::BadParams(words) => Self::with_message("bad-params", words),
            Failure::Unavailable(words) => Self::with_message("unavailable", words),
            Failure::Lost(words) => Self::with_message("may-have-been-sent", words),
            Failure::Gone(words) => Self::with_message("gone", words),
        }
    }
}

impl From<Unread> for Failure {
    fn from(unread: Unread) -> Self {
        if unread.gone {
            Self::Gone(unread.words)
        } else {
            Self::Unavailable(unread.words)
        }
    }
}

/// The work of a call: the session and the params it read.
type Work<P, T> = fn(&Session, P) -> Result<T, Failure>;

/// Answers the calls of the page to `name` with `work`, given the params as `P` reads them. Calls
/// run at the same time as each other.
fn call<P: DeserializeOwned + 'static, T: Serialize + 'static>(
    options: Options,
    session: &Arc<Session>,
    name: &'static str,
    work: Work<P, T>,
) -> Options {
    let session = Arc::clone(session);
    options.call(name, move |params: Value, _: &Call| {
        let params =
            params::parse::<P>(params).map_err(|why| ViewError::with_message("bad-params", why))?;
        work(&session, params).map_err(ViewError::from)
    })
}

/// The calls and the topic the page may use, answered from `session`.
pub fn serve(options: Options, session: &Arc<Session>) -> Options {
    let options = session::calls(options, session);
    let options = detail::calls(options, session);
    let options = write::calls(options, session);
    let options = new::calls(options, session);
    let options = work::calls(options, session);
    lists::topic(options, session)
}
