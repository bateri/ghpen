//! What GitHub says, asked with `gh` and nothing else: GraphQL (`gh api graphql --input -`, the body
//! on stdin, one line) and REST (`gh api <path>`), as the person `gh` is signed in as. The program
//! holds no key, runs no `gh auth token`, and puts no text of GitHub's or the person's in an argument
//! of the child.
//!
//!   exec      running `gh` (a trait, so that a test says what it answers)
//!   queries   the operations asked, by name
//!   read      the answers read into the model
//!   validate  what may stand in an argument
//!   write     the writes there are (a closed list), and the only door they go out through

pub mod create;
pub mod detail;
pub mod diff;
pub mod exec;
pub mod log;
pub mod queries;
pub mod read;
pub mod validate;
pub mod write;

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use exec::{Call, Gh, LIST_SECONDS, LOG_SECONDS, VERSION_SECONDS};

/// Why GitHub did not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// `gh` is not there.
    Missing,
    /// `gh` is there and not signed in to GitHub: what it says.
    SignedOut(String),
    /// GitHub asks to wait; until when (seconds since the epoch), where it said.
    RateLimited { until: Option<u64> },
    /// `gh` ran and GitHub did not tell it: the words.
    Failed(String),
    /// GitHub answered, for a repository it showed, that the pull request, issue or discussion asked
    /// for is not there (any more): the words. A repository it did not show is a `Failed` (it may be one
    /// the person cannot see now), so is every question that could not be asked.
    Gone(String),
}

impl Problem {
    /// The words for the person.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Missing => "gh, GitHub's command, is not installed".to_owned(),
            Self::SignedOut(why) | Self::Failed(why) | Self::Gone(why) => why.clone(),
            Self::RateLimited { .. } => "GitHub asks to wait".to_owned(),
        }
    }
}

/// The first line of what `gh` said, without its own `gh: ` before it.
fn words(said: &str) -> String {
    let line = said
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("GitHub did not answer");
    let line = line.strip_prefix("gh: ").unwrap_or(line);
    line.chars().take(300).collect()
}

/// Whether what `gh` said on failing is that it is not signed in to GitHub.
fn signed_out(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    said.contains("gh auth login")
        || said.contains("not logged")
        || said.contains("authentication required")
        || said.contains("(http 401)")
        || said.contains("bad credentials")
}

/// Whether what was said is a rate limit.
fn rate_limited(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    said.contains("rate limit") || said.contains("rate_limited") || said.contains("abuse detection")
}

/// GitHub, through one `gh`.
pub struct Client {
    gh: Arc<dyn Gh>,
}

impl Client {
    #[must_use]
    pub fn new(gh: Arc<dyn Gh>) -> Self {
        Self { gh }
    }

    fn run(
        &self,
        args: &[String],
        stdin: Option<&str>,
        seconds: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<crate::work::runner::Ran, Problem> {
        self.run_in(args, stdin, seconds, None, None, stopped)
    }

    fn run_in(
        &self,
        args: &[String],
        stdin: Option<&str>,
        seconds: u64,
        dir: Option<&Path>,
        max: Option<usize>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<crate::work::runner::Ran, Problem> {
        // A read is a read: what looks like a write goes out through `write` or not at all.
        if write::looks_like_write(args, stdin) {
            return Err(Problem::Failed(
                "a write was asked for as a read, and is not made".to_owned(),
            ));
        }
        let call = Call {
            args,
            stdin,
            limit: Duration::from_secs(seconds),
            dir,
            max,
        };
        match self.gh.run(&call, stopped) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => Err(Problem::Missing),
            Err(why) if why.kind() == io::ErrorKind::TimedOut => Err(Problem::Failed(format!(
                "GitHub did not answer in {seconds} seconds"
            ))),
            Err(why) => Err(Problem::Failed(format!("gh could not be run: {why}"))),
            Ok(ran) => Ok(ran),
        }
    }

    /// Whether `gh` is there: `gh --version`, which asks GitHub nothing. A `gh` that does not say its
    /// version is not one.
    #[must_use]
    pub fn here(&self) -> bool {
        self.run(&["--version".to_owned()], None, VERSION_SECONDS, &|| false)
            .is_ok_and(|ran| ran.ok)
    }

    /// What was said of a failed run, as a problem.
    fn refused(&self, ran: &crate::work::runner::Ran, stopped: &dyn Fn() -> bool) -> Problem {
        let said = format!("{}\n{}", ran.err, ran.out);
        if signed_out(&said) {
            Problem::SignedOut(words(&ran.err))
        } else if rate_limited(&said) {
            Problem::RateLimited {
                until: self.rate_reset(stopped),
            }
        } else {
            Problem::Failed(words(&ran.reason(&ran.out)))
        }
    }

    /// When the limit GitHub asked to wait for is over: what `gh api rate_limit` says (asking it
    /// costs no call of the limit).
    fn rate_reset(&self, stopped: &dyn Fn() -> bool) -> Option<u64> {
        let args = ["api".to_owned(), "rate_limit".to_owned()];
        let ran = self.run(&args, None, VERSION_SECONDS, stopped).ok()?;
        let value: Value = serde_json::from_str(&ran.out).ok()?;
        let resources = value.get("resources")?.as_object()?;
        let spent = resources
            .values()
            .filter(|resource| resource.get("remaining").and_then(Value::as_u64) == Some(0))
            .filter_map(|resource| resource.get("reset").and_then(Value::as_u64))
            .max();
        // (Where no resource is spent it is a secondary limit, which has no reset of its own.)
        spent
    }

    /// Asks GitHub's GraphQL the operation `name` of `query`, with `variables`, and gives its `data`.
    /// The body is one line on the child's stdin (a raw line break in it is `HTTP 400`).
    ///
    /// # Errors
    ///
    /// Why GitHub did not say.
    pub fn graphql(
        &self,
        name: &str,
        query: &str,
        variables: &Value,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Value, Problem> {
        let body =
            json!({ "operationName": name, "query": query, "variables": variables }).to_string();
        let args: Vec<String> = ["api", "graphql", "--input", "-"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let ran = self.run(&args, Some(&body), LIST_SECONDS, stopped)?;
        let answer: Option<Value> = serde_json::from_str(&ran.out).ok();
        // (`gh` ends with 1 where the answer has `errors`, with the `data` that could be had beside them:
        // that is the answer of an organization that wants SAML for some of its repositories, and what
        // can be read is shown.)
        // Only data that holds something counts (`{"repository": null}` is a refusal with its words), and
        // never beside a rate limit.
        let partial = answer.as_ref().is_some_and(|answer| {
            let limited = answer
                .get("errors")
                .and_then(Value::as_array)
                .is_some_and(|errors| {
                    errors.iter().any(|error| {
                        error.get("type").and_then(Value::as_str) == Some("RATE_LIMITED")
                    })
                });
            !limited
                && answer
                    .get("data")
                    .and_then(Value::as_object)
                    .is_some_and(|data| data.values().any(|value| !value.is_null()))
        });
        if !ran.ok && !partial {
            // (A refused call's body is on stdout as well as its words on stderr.)
            return Err(self.refused(&ran, stopped));
        }
        let Some(answer) = answer else {
            return Err(Problem::Failed(
                "GitHub answered with what is not JSON".to_owned(),
            ));
        };
        let data = answer.get("data").filter(|data| !data.is_null());
        if let Some(errors) = answer.get("errors").and_then(Value::as_array)
            && data.is_none()
        {
            let first = errors.first();
            let message = first
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("GitHub did not answer");
            if first
                .and_then(|error| error.get("type"))
                .and_then(Value::as_str)
                == Some("RATE_LIMITED")
                || rate_limited(message)
            {
                return Err(Problem::RateLimited {
                    until: self.rate_reset(stopped),
                });
            }
            return Err(Problem::Failed(words(message)));
        }
        data.cloned()
            .ok_or_else(|| Problem::Failed("GitHub answered with no data".to_owned()))
    }

    /// Asks GitHub's REST `path` (`notifications?all=true`) and gives what it says, as text.
    ///
    /// # Errors
    ///
    /// Why GitHub did not say.
    pub fn rest(&self, path: &str, stopped: &dyn Fn() -> bool) -> Result<String, Problem> {
        let args = vec!["api".to_owned(), path.to_owned()];
        let ran = self.run(&args, None, LIST_SECONDS, stopped)?;
        if ran.ok {
            Ok(ran.out)
        } else {
            Err(self.refused(&ran, stopped))
        }
    }

    /// The log of the job `job` of the repository `repo`, as text, at most `max` bytes of it (a job's log
    /// is plain text; GitHub sends it from a redirect, which `gh` follows).
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or GitHub did not say.
    pub fn job_log(
        &self,
        repo: &str,
        job: u64,
        max: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<String, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let args = vec![
            "api".to_owned(),
            format!("repos/{owner}/{name}/actions/jobs/{job}/logs"),
        ];
        let ran = self.run_in(&args, None, LOG_SECONDS, None, Some(max), stopped)?;
        if ran.ok {
            Ok(ran.out)
        } else {
            Err(self.refused(&ran, stopped))
        }
    }

    /// The repository (`owner/name`) of the folder `dir`, where it is one of GitHub's: what `gh repo view`
    /// says there. Nothing where it is not (or `gh` cannot tell).
    #[must_use]
    pub fn repo_of(&self, dir: &Path, stopped: &dyn Fn() -> bool) -> Option<String> {
        let args: Vec<String> = [
            "repo",
            "view",
            "--json",
            "nameWithOwner",
            "-q",
            ".nameWithOwner",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let ran = self
            .run_in(&args, None, VERSION_SECONDS, Some(dir), Some(1024), stopped)
            .ok()?;
        let name = ran.out.trim().to_owned();
        (ran.ok && validate::repo(&name).is_some()).then_some(name)
    }

    /// Who `gh` is signed in as.
    ///
    /// # Errors
    ///
    /// Why GitHub did not say.
    pub fn viewer(&self, stopped: &dyn Fn() -> bool) -> Result<String, Problem> {
        self.who(stopped).map(|(login, _)| login)
    }

    /// Who `gh` is signed in as: the login, and GitHub's id of them where it told it.
    ///
    /// # Errors
    ///
    /// Why GitHub did not say.
    pub fn who(&self, stopped: &dyn Fn() -> bool) -> Result<(String, Option<String>), Problem> {
        let data = self.graphql("Viewer", queries::VIEWER, &json!({}), stopped)?;
        read::viewer(&data)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::work::runner::Ran;

    /// A `gh` that answers what it is given, and keeps what it was asked.
    struct Scripted {
        answers: Mutex<Vec<io::Result<Ran>>>,
        asked: Mutex<Vec<(Vec<String>, Option<String>)>>,
    }

    impl Scripted {
        fn new(mut answers: Vec<io::Result<Ran>>) -> Arc<Self> {
            answers.reverse();
            Arc::new(Self {
                answers: Mutex::new(answers),
                asked: Mutex::new(Vec::new()),
            })
        }
    }

    impl Gh for Scripted {
        fn run(&self, call: &Call<'_>, _: &dyn Fn() -> bool) -> io::Result<Ran> {
            self.asked
                .lock()
                .unwrap()
                .push((call.args.to_vec(), call.stdin.map(str::to_owned)));
            self.answers
                .lock()
                .unwrap()
                .pop()
                .unwrap_or_else(|| Err(io::Error::other("no more answers")))
        }
    }

    fn said(ok: bool, out: &str, err: &str) -> io::Result<Ran> {
        Ok(Ran {
            ok,
            out: out.to_owned(),
            err: err.to_owned(),
        })
    }

    #[test]
    fn a_graphql_call_puts_its_body_on_stdin_as_one_line_and_none_of_it_in_the_arguments() {
        let gh = Scripted::new(vec![said(
            true,
            r#"{"data":{"viewer":{"login":"ada"}}}"#,
            "",
        )]);
        let client = Client::new(gh.clone());
        let login = client.viewer(&|| false).unwrap();
        assert_eq!(login, "ada");
        let asked = gh.asked.lock().unwrap();
        assert_eq!(asked[0].0, ["api", "graphql", "--input", "-"]);
        let body = asked[0].1.as_ref().unwrap();
        assert!(!body.contains('\n'));
        assert!(body.contains(r#""operationName":"Viewer""#));
    }

    #[test]
    fn a_gh_that_is_not_there_is_missing_and_one_that_asks_to_sign_in_is_signed_out() {
        let gone = Client::new(Arc::new(exec::Absent));
        assert_eq!(gone.viewer(&|| false), Err(Problem::Missing));
        assert!(!gone.here());
        let out = Client::new(Scripted::new(vec![said(
            false,
            "",
            "To get started with GitHub CLI, please run:  gh auth login\n",
        )]));
        assert!(matches!(out.viewer(&|| false), Err(Problem::SignedOut(_))));
    }

    #[test]
    fn a_rate_limit_is_told_with_the_hour_it_is_over_where_gh_says_it() {
        let reset = r#"{"resources":{"core":{"remaining":4000,"reset":1000},"graphql":{"remaining":0,"reset":1795000000}}}"#;
        let client = Client::new(Scripted::new(vec![
            said(
                true,
                r#"{"data":null,"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}]}"#,
                "",
            ),
            said(true, reset, ""),
        ]));
        assert_eq!(
            client.viewer(&|| false),
            Err(Problem::RateLimited {
                until: Some(1_795_000_000)
            })
        );
    }

    #[test]
    fn partial_data_with_errors_is_taken_and_errors_without_data_are_the_reason() {
        let partial = Client::new(Scripted::new(vec![said(
            true,
            r#"{"data":{"viewer":{"login":"ada"}},"errors":[{"message":"SAML"}]}"#,
            "",
        )]));
        assert_eq!(partial.viewer(&|| false).unwrap(), "ada");
        let none = Client::new(Scripted::new(vec![said(
            true,
            r#"{"data":null,"errors":[{"message":"Field 'x' doesn't exist"}]}"#,
            "",
        )]));
        assert_eq!(
            none.viewer(&|| false),
            Err(Problem::Failed("Field 'x' doesn't exist".to_owned()))
        );
    }

    #[test]
    fn partial_data_is_taken_where_gh_ended_with_one_as_it_does_for_errors() {
        let partial = Client::new(Scripted::new(vec![said(
            false,
            r#"{"data":{"viewer":{"login":"ada"}},"errors":[{"message":"Resource protected by organization SAML enforcement"}]}"#,
            "gh: Resource protected by organization SAML enforcement",
        )]));
        assert_eq!(partial.viewer(&|| false).unwrap(), "ada");
        // (A call GitHub refused has no data: its words are the reason.)
        let refused = Client::new(Scripted::new(vec![said(
            false,
            r#"{"message":"Bad credentials"}"#,
            "gh: Bad credentials (HTTP 401)",
        )]));
        assert!(matches!(
            refused.viewer(&|| false),
            Err(Problem::SignedOut(_))
        ));
    }

    #[test]
    fn an_answer_with_nothing_in_its_data_is_a_refusal_with_its_words_even_where_gh_ended_with_one()
    {
        // Nothing is held under `repository`: GitHub's words are the reason, not a reader's own.
        let none = Client::new(Scripted::new(vec![said(
            false,
            r#"{"data":{"repository":null},"errors":[{"type":"FORBIDDEN","message":"Resource not accessible"}]}"#,
            "gh: Resource not accessible",
        )]));
        let called = none.graphql("Q", "query Q { repository { id } }", &json!({}), &|| false);
        assert_eq!(
            called,
            Err(Problem::Failed("Resource not accessible".to_owned()))
        );
        // A limit with data beside it still pauses.
        let limited = Client::new(Scripted::new(vec![
            said(
                false,
                r#"{"data":{"viewer":{"login":"ada"}},"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}]}"#,
                "gh: API rate limit exceeded",
            ),
            said(true, r#"{"resources":{}}"#, ""),
        ]));
        assert_eq!(
            limited.viewer(&|| false),
            Err(Problem::RateLimited { until: None })
        );
    }

    #[test]
    fn a_limit_that_spends_no_resource_is_told_with_no_hour() {
        let reset = r#"{"resources":{"core":{"remaining":4000,"reset":1000},"graphql":{"remaining":4000,"reset":1795000000}}}"#;
        let client = Client::new(Scripted::new(vec![
            said(
                true,
                r#"{"data":null,"errors":[{"type":"RATE_LIMITED","message":"You have exceeded a secondary rate limit"}]}"#,
                "",
            ),
            said(true, reset, ""),
        ]));
        assert_eq!(
            client.viewer(&|| false),
            Err(Problem::RateLimited { until: None })
        );
    }

    #[test]
    fn what_gh_says_of_a_failure_is_its_first_line_without_its_own_prefix() {
        assert_eq!(
            words("\ngh: Not Found (HTTP 404)\nmore"),
            "Not Found (HTTP 404)"
        );
        assert_eq!(words(""), "GitHub did not answer");
    }
}
