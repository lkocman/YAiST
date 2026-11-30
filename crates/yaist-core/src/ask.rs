//! Questions a running action puts to the user: a package conflict, a
//! license, a signing key. The client answers them; with no client to ask
//! (headless runs, panel loads) the action takes the default answer.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::BoxFuture;

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// What is sent back to the tool, e.g. `1` or `y`.
    pub value: String,
    pub label: String,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub title: String,
    /// Shown as is: the tool's own description of the problem.
    pub text: String,
    pub choices: Vec<Choice>,
}

impl Question {
    pub fn default_choice(&self) -> Option<&Choice> {
        self.choices.iter().find(|c| c.default).or(self.choices.last())
    }
}

/// Puts a question to the user and resolves to the chosen value; `None` when
/// the question was dropped (the client went away).
pub type Asker = Arc<dyn Fn(Question) -> BoxFuture<Option<String>> + Send + Sync>;

tokio::task_local! {
    static ASKER: Asker;
    /// When the question being asked stops waiting (see [`ask_within`]).
    static DEADLINE: Instant;
}

/// Runs `f` with `asker` answering the questions its actions ask.
pub async fn asking<F: Future>(asker: Asker, f: F) -> F::Output {
    ASKER.scope(asker, f).await
}

/// Asks the user, when someone is there to answer. The question and the
/// answer go to the change's log, so it shows later what was decided.
pub async fn ask(q: Question) -> Option<String> {
    let asker = ASKER.try_with(Arc::clone).ok()?;
    crate::log::line(&format!("? {}", q.title));
    for l in q.text.lines() {
        crate::log::line(&format!("  {l}"));
    }
    let answer = asker(q.clone()).await;
    let label = answer.as_ref().and_then(|a| q.choices.iter().find(|c| &c.value == a)).map_or("no answer", |c| c.label.as_str());
    crate::log::line(&format!("> {label}"));
    answer
}

/// Like [`ask`], but waits only `limit`: no answer by then is `None`, as
/// with nobody to ask. For changes that undo themselves unless the user
/// keeps them (a network setup that may have cut the connection). Clients
/// show the time left, from [`deadline`].
pub async fn ask_within(q: Question, limit: Duration) -> Option<String> {
    let until = Instant::now() + limit;
    match tokio::time::timeout(limit, DEADLINE.scope(until, ask(q))).await {
        Ok(answer) => answer,
        Err(_) => {
            crate::log::line("> no answer in time");
            None
        }
    }
}

/// When the question being put to the client stops waiting, if it does:
/// for askers, while [`ask_within`] calls them.
pub fn deadline() -> Option<Instant> {
    DEADLINE.try_with(|d| *d).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question() -> Question {
        Question {
            title: "Keep this setup?".into(),
            text: String::new(),
            choices: vec![Choice { value: "keep".into(), label: "Keep".into(), default: false }],
        }
    }

    #[tokio::test]
    async fn no_answer_in_time_is_none() {
        let seen = Arc::new(std::sync::Mutex::new(None));
        let s = seen.clone();
        let asker: Asker = Arc::new(move |_| {
            *s.lock().unwrap() = deadline();
            Box::pin(std::future::pending())
        });
        let answer = asking(asker, ask_within(question(), Duration::from_millis(50))).await;
        assert_eq!(answer, None);
        assert!(seen.lock().unwrap().is_some(), "the asker sees the deadline");
    }

    #[tokio::test]
    async fn an_answer_in_time_counts() {
        let asker: Asker = Arc::new(|_| Box::pin(async { Some("keep".to_owned()) }));
        assert_eq!(asking(asker, ask_within(question(), Duration::from_secs(5))).await.as_deref(), Some("keep"));
        assert_eq!(deadline(), None);
    }
}
