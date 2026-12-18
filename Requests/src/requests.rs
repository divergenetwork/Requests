//! The requests this tool has made: the outgoing ones, their waiters,
//! and what becomes of an answer.
//!
//! The rules:
//!
//! 1. **An outgoing request is in memory, and nowhere else.** The
//!    daemon keeps one only while this tool's scope for it is open, so
//!    one that the tool's or the daemon's stop ended is gone, and
//!    nothing of it is kept.
//! 2. **A wait running out ends nothing.** The request stays outgoing,
//!    and may be waited for again.
//! 3. **An answer goes to whoever is waiting, and is then gone.**
//!    Every call waiting for the request when its answer comes is
//!    handed it.
//! 4. **An answer nobody is waiting for is kept in the database**,
//!    until it is read, once. It is kept too where every call that
//!    waited went before it could be handed the answer. Where the
//!    database cannot be written, the answer stays in memory, for as
//!    long as the container lives. **The agent that made the request
//!    is then sent a message**, [`notice`], since no call of its is
//!    there to be given the answer. A request that no agent made, a
//!    person's through the daemon, is nobody's to tell.
//! 5. **A request that ends with no answer is gone.** Whoever is
//!    waiting for it is told why.
//! 6. **At most [`MOST`] are outgoing at once.**
//! 7. **A request is known by its index**, which the database draws,
//!    and no index names two requests: see [`store`](crate::store).

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use diverge_sdk::daemon::creator::Creator;
use diverge_sdk::daemon::endpoints::requests::create::client::request::To;
use diverge_sdk::daemon::key;
use rmcp::model::ContentBlock;
use tokio::sync::watch;

use crate::ask::{Event, Events};
use crate::state::Shared;
use crate::store::{self, Answered};

/// How many requests are outgoing at most: rule 6.
pub const MOST: usize = 64;

/// How many times keeping an answer is tried: rule 4.
const KEPT: u32 = 3;

/// Where an outgoing request has got to.
enum Phase {
    /// Nobody has answered.
    Outgoing,
    /// It was answered, and is in memory still: a call is being handed
    /// the answer, or the answer is being kept.
    Answered {
        response: Vec<ContentBlock>,
        from: Creator,
        answered: DateTime<Utc>,
        /// Whether any call was handed it.
        handed: bool,
    },
    /// It ended with no answer, and calls that waited for it have yet
    /// to be told why.
    Ended(String),
}

/// One request, in memory: rule 1.
struct Entry {
    /// What was asked.
    request: String,
    /// When.
    asked: DateTime<Utc>,
    /// The agent that made it, where an agent did.
    asker: Option<key::Agent>,
    /// Who was sent it, so far.
    delivered: Vec<Creator>,
    phase: Phase,
    /// How many calls are waiting for it.
    waiting: usize,
    /// Told whenever `phase` changes.
    changed: watch::Sender<()>,
}

impl Entry {
    /// The answer, where there is one.
    fn answer(&self, index: u64) -> Option<Answered> {
        let Phase::Answered { response, from, answered, .. } = &self.phase else { return None };
        Some(Answered { index, request: self.request.clone(), asked: self.asked, response: response.clone(), from: from.clone(), answered: *answered })
    }

    /// The answer, handed to a call: rule 3. Nothing where there is
    /// none.
    fn hand(&mut self, index: u64) -> Option<Answered> {
        if let Phase::Answered { handed, .. } = &mut self.phase {
            *handed = true;
        }
        self.answer(index)
    }
}

#[derive(Default)]
struct Inner {
    entries: BTreeMap<u64, Entry>,
    /// How many requests are being made, and are in `entries` not yet.
    making: usize,
}

/// The requests in memory.
#[derive(Default)]
pub struct Requests {
    inner: Mutex<Inner>,
}

impl Requests {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A request that is being made: counted as outgoing until it is one,
/// or is not to be. Rule 6.
struct Making<'a>(&'a Requests);

impl Drop for Making<'_> {
    fn drop(&mut self) {
        self.0.lock().making -= 1;
    }
}

/// A call that is waiting for a request. Let go, it waits no longer,
/// and what nobody waits for any more is dealt with: rules 3 to 5.
struct Waiting {
    state: Shared,
    index: u64,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let keep = {
            let mut inner = self.state.requests.lock();
            let Some(entry) = inner.entries.get_mut(&self.index) else { return };
            entry.waiting = entry.waiting.saturating_sub(1);
            if entry.waiting > 0 {
                return;
            }
            match entry.phase {
                Phase::Outgoing => false,
                // Rule 4: every call that waited went before it was handed the answer.
                Phase::Answered { handed: false, .. } => true,
                // Rules 3 and 5: everyone that waited was told.
                Phase::Answered { handed: true, .. } | Phase::Ended(_) => {
                    inner.entries.remove(&self.index);
                    false
                }
            }
        };
        if keep && let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let (state, index) = (self.state.clone(), self.index);
            runtime.spawn(async move { settle(&state, index).await });
        }
    }
}

/// What a wait came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Waited {
    /// The answer: rule 3.
    Answered(Answered),
    /// No answer yet, and who was sent the request so far: rule 2.
    Outgoing(Vec<Creator>),
}

/// A request, as it is listed.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    /// Its index.
    pub index: u64,
    /// What was asked.
    pub request: String,
    /// When.
    pub asked: DateTime<Utc>,
    /// Who was sent it so far, where it is outgoing; who answered, and
    /// when, where it is answered and unread.
    pub state: Result<(Creator, DateTime<Utc>), Vec<Creator>>,
}

/// That no request has `index`, and what that may mean: rules 1, 3
/// and 5.
fn none(index: u64) -> String {
    format!("no request has index {index}: none was made with it, its response was read already, or it ended before it was answered, as every outgoing request does when the tool or the daemon stops")
}

/// That request `index` ended with no answer: rule 5.
fn ended(index: u64, why: &str) -> String {
    format!("request {index} ended with no answer, and is gone: {why}. `create_request` asks again")
}

/// What the agent that made request `index` is sent where its answer
/// came and no call was waiting for it: rule 4.
pub fn notice(index: u64) -> String {
    format!("<Requests>\nRequest {index} has received its response.\n</Requests>")
}

/// Make a request of `to`, for `asker`, the agent that asks for it
/// where one does, and answer its index: rules 1, 6 and 7.
pub async fn create(state: &Shared, request: String, to: To, asker: Option<key::Agent>) -> Result<u64, String> {
    // Rule 6.
    let _making = {
        let mut inner = state.requests.lock();
        let outgoing = inner.entries.values().filter(|entry| matches!(entry.phase, Phase::Outgoing)).count() + inner.making;
        if outgoing >= MOST {
            return Err(format!("{MOST} requests are outgoing, and no more are at once: wait for one to be answered"));
        }
        inner.making += 1;
        Making(&state.requests)
    };
    // The database is reached before anybody is asked, so that a
    // request is not made that could be given no index.
    let instance = state.store.instance(&state.client).await?;
    let events = state.ask.create(&state.client, request.clone(), to, true).await?;
    // Let go here, the events are too, and the request is taken back.
    let index = store::next(instance).await?;
    let (changed, _) = watch::channel(());
    state.requests.lock().entries.insert(index, Entry { request, asked: Utc::now(), asker, delivered: Vec::new(), phase: Phase::Outgoing, waiting: 0, changed });
    tokio::spawn(follow(state.clone(), index, events));
    Ok(index)
}

/// Follow a request to its end: rules 3 to 5.
async fn follow(state: Shared, index: u64, mut events: Events) {
    loop {
        let event = events.recv().await.unwrap_or_else(|| Event::Ended("the request was let go".to_string()));
        let keep = {
            let mut inner = state.requests.lock();
            let Some(entry) = inner.entries.get_mut(&index) else { return };
            match event {
                Event::Delivered(to) => {
                    if !entry.delivered.contains(&to) {
                        entry.delivered.push(to);
                    }
                    continue;
                }
                Event::Responded { response, from } => {
                    entry.phase = Phase::Answered { response, from, answered: Utc::now(), handed: false };
                    entry.changed.send_replace(());
                    // Rule 3, or rule 4.
                    entry.waiting == 0
                }
                // Rule 5.
                Event::Ended(why) => {
                    if entry.waiting == 0 {
                        inner.entries.remove(&index);
                    } else {
                        entry.phase = Phase::Ended(why);
                        entry.changed.send_replace(());
                    }
                    false
                }
            }
        };
        if keep {
            settle(&state, index).await;
        }
        return;
    }
}

/// Keep the answer to `index` that nobody was handed, and hold it in
/// memory no longer: rule 4.
async fn settle(state: &Shared, index: u64) {
    let found = match state.requests.lock().entries.get(&index) {
        Some(entry) if entry.waiting == 0 && matches!(entry.phase, Phase::Answered { handed: false, .. }) => entry.answer(index).map(|answered| (answered, entry.asker.clone())),
        _ => None,
    };
    let Some((answered, asker)) = found else { return };
    let mut attempt = 1;
    let instance = loop {
        let kept = async {
            let instance = state.store.instance(&state.client).await?;
            store::keep(instance, &answered).await?;
            Ok::<_, String>(instance)
        };
        match kept.await {
            Ok(instance) => break Some(instance),
            // It stays in memory, answered and unread.
            Err(_) if attempt == KEPT => break None,
            Err(_) => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    };
    // Where a call was handed it from memory meanwhile, it was read:
    // it is not to be kept, and there is nothing to tell.
    let read = {
        let mut inner = state.requests.lock();
        match inner.entries.get(&index) {
            Some(entry) if matches!(entry.phase, Phase::Answered { handed: false, .. }) => {
                // Kept, it is held in memory no longer.
                if instance.is_some() {
                    inner.entries.remove(&index);
                }
                false
            }
            _ => true,
        }
    };
    if read {
        if let Some(instance) = instance {
            let _ = store::take(instance, index).await;
        }
        return;
    }
    // Its answer is there to be read, and no call of the agent's is
    // waiting to be given it. A message that cannot be sent is not
    // sent again: the answer is listed all the same.
    if let Some(agent) = asker {
        let _ = state.ask.tell(&state.client, &agent, notice(index)).await;
    }
}

/// What a look at a request in memory finds.
enum Found {
    /// It is not in memory.
    Nothing,
    /// Its answer, handed over.
    Answer(Answered),
    /// It is outgoing.
    Outgoing(Vec<Creator>),
    /// It ended, and why.
    Ended(String),
}

/// Look at request `index` in memory, and take its answer where it
/// has one. `waiting` says the caller is counted among its waiters,
/// and so is not the one to remove it.
fn look(inner: &mut Inner, index: u64, waiting: bool) -> Found {
    let Some(entry) = inner.entries.get_mut(&index) else { return Found::Nothing };
    match &entry.phase {
        Phase::Outgoing => Found::Outgoing(entry.delivered.clone()),
        Phase::Ended(why) => Found::Ended(why.clone()),
        Phase::Answered { .. } => {
            let answered = entry.hand(index);
            if !waiting && entry.waiting == 0 {
                inner.entries.remove(&index);
            }
            answered.map_or(Found::Nothing, Found::Answer)
        }
    }
}

/// The answer the database keeps for `index`, read and kept no
/// longer; or that no request has that index.
async fn kept(state: &Shared, index: u64) -> Result<Answered, String> {
    let instance = state.store.instance(&state.client).await?;
    store::take(instance, index).await?.ok_or_else(|| none(index))
}

/// Wait for the answer to request `index`, for `limit` at most: rules
/// 2, 3 and 5.
pub async fn wait(state: &Shared, index: u64, limit: Duration) -> Result<Waited, String> {
    // What there is now, and where there is no answer, a place among
    // the request's waiters.
    let found = {
        let mut inner = state.requests.lock();
        match look(&mut inner, index, false) {
            Found::Outgoing(_) => {
                let entry = inner.entries.get_mut(&index).ok_or_else(|| none(index))?;
                entry.waiting += 1;
                Err((entry.changed.subscribe(), Waiting { state: state.clone(), index }))
            }
            found => Ok(found),
        }
    };
    let (mut changed, _waiting) = match found {
        Ok(Found::Answer(answered)) => return Ok(Waited::Answered(answered)),
        Ok(Found::Ended(why)) => return Err(ended(index, &why)),
        Ok(_) => return kept(state, index).await.map(Waited::Answered),
        Err(waiting) => waiting,
    };
    let over = tokio::time::sleep(limit);
    tokio::pin!(over);
    loop {
        let late = tokio::select! {
            () = &mut over => true,
            // An error is the request gone from memory, which the look below finds.
            _ = changed.changed() => false,
        };
        // Looked at as the wait runs out too: an answer that came at
        // that moment is handed over, and not left with nobody.
        let found = look(&mut state.requests.lock(), index, true);
        match found {
            Found::Answer(answered) => return Ok(Waited::Answered(answered)),
            Found::Ended(why) => return Err(ended(index, &why)),
            // Rule 2.
            Found::Outgoing(delivered) if late => return Ok(Waited::Outgoing(delivered)),
            Found::Outgoing(_) => {}
            Found::Nothing => return kept(state, index).await.map(Waited::Answered),
        }
    }
}

/// Read the answer to request `index`, which is then gone: rules 3
/// and 4. One that is outgoing has none to read.
pub async fn read(state: &Shared, index: u64) -> Result<Answered, String> {
    let found = look(&mut state.requests.lock(), index, false);
    match found {
        Found::Answer(answered) => Ok(answered),
        Found::Outgoing(_) => Err(format!("request {index} is outgoing: nobody has answered it. `wait_request` waits for its answer")),
        Found::Ended(why) => Err(ended(index, &why)),
        Found::Nothing => kept(state, index).await,
    }
}

/// Every request that is outgoing, and every one that is answered and
/// unread, by index.
pub async fn list(state: &Shared) -> Result<Vec<Listed>, String> {
    let instance = state.store.instance(&state.client).await?;
    let unread = store::unread(instance).await?;
    let mut listed: BTreeMap<u64, Listed> = unread.into_iter().map(|kept| (kept.index, Listed { index: kept.index, request: kept.request, asked: kept.asked, state: Ok((kept.from, kept.answered)) })).collect();
    // What memory says of a request is the later word.
    for (index, entry) in &state.requests.lock().entries {
        let state = match &entry.phase {
            Phase::Outgoing => Err(entry.delivered.clone()),
            Phase::Answered { from, answered, handed: false, .. } => Ok((from.clone(), *answered)),
            // Read, or ended: a call is being told, and it is gone.
            Phase::Answered { handed: true, .. } | Phase::Ended(_) => {
                listed.remove(index);
                continue;
            }
        };
        listed.insert(*index, Listed { index: *index, request: entry.request.clone(), asked: entry.asked, state });
    }
    Ok(listed.into_values().collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::ask::fake::Fake;
    use crate::ask::{Ask, Event};
    use crate::state::{State, faked as state};
    use crate::store::Store;

    fn alice() -> Creator {
        serde_json::from_value(json!({ "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } })).expect("an account")
    }

    fn yes() -> Event {
        Event::Responded { response: vec![ContentBlock::text("yes")], from: alice() }
    }

    const SHORT: Duration = Duration::from_millis(50);
    const LONG: Duration = Duration::from_secs(30);

    /// Until `done` says so, for a few seconds at most.
    async fn until(what: &str, mut done: impl AsyncFnMut() -> bool) {
        for _ in 0..200 {
            if done().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("{what} did not come to be");
    }

    fn run(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(test);
    }

    #[test]
    fn an_answer_goes_to_whoever_waits_and_is_then_gone() {
        run(async {
            let Some((state, fake, _)) = state("waited").await else { return };
            let index = create(&state, "Deploy to production?".to_string(), To::All, None).await.expect("made");
            assert_eq!(index, 0);
            // Rule 2: a wait that runs out says who was sent it, and ends nothing.
            fake.say(0, Event::Delivered(alice()));
            until("the delivery", async || matches!(wait(&state, index, Duration::ZERO).await, Ok(Waited::Outgoing(to)) if to == [alice()])).await;
            assert_eq!(wait(&state, index, SHORT).await, Ok(Waited::Outgoing(vec![alice()])));
            assert!(!fake.made.lock().expect("the fake")[0].events.is_closed());
            let listed = list(&state).await.expect("listed");
            assert_eq!((listed.len(), listed[0].index, listed[0].request.as_str(), &listed[0].state), (1, 0, "Deploy to production?", &Err(vec![alice()])));
            // Rule 3: two calls wait, and both are handed the answer.
            let (one, two) = (tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } }), tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } }));
            until("two waiters", async || state.requests.lock().entries.get(&index).is_some_and(|entry| entry.waiting == 2)).await;
            fake.say(0, yes());
            for waited in [one.await.expect("waited"), two.await.expect("waited")] {
                let Ok(Waited::Answered(answered)) = waited else { panic!("{waited:?}") };
                assert_eq!((answered.index, answered.request.as_str(), answered.response, answered.from), (0, "Deploy to production?", vec![ContentBlock::text("yes")], alice()));
            }
            // And it is gone: from the list, from memory, and it was never kept.
            assert_eq!(list(&state).await, Ok(Vec::new()));
            assert_eq!(wait(&state, index, Duration::ZERO).await, Err(none(index)));
            assert_eq!(read(&state, index).await, Err(none(index)));
        });
    }

    #[test]
    fn an_answer_nobody_waits_for_is_kept_until_it_is_read() {
        run(async {
            let Some((state, fake, url)) = state("kept").await else { return };
            let first = create(&state, "one".to_string(), To::All, None).await.expect("made");
            let second = create(&state, "two".to_string(), To::All, None).await.expect("made");
            assert_eq!((first, second), (0, 1));
            // One that is outgoing has no answer to read.
            assert!(read(&state, first).await.expect_err("outgoing").contains("is outgoing"));
            // Rule 4: answered with nobody waiting, it goes to the database and leaves memory.
            fake.say(0, yes());
            until("the answer kept", async || !state.requests.lock().entries.contains_key(&first)).await;
            let listed = list(&state).await.expect("listed");
            assert_eq!(listed.iter().map(|listed| (listed.index, listed.state.is_ok())).collect::<Vec<_>>(), [(0, true), (1, false)]);
            // A container that starts again has the answer, has no outgoing request, and counts on.
            let again: Shared = Arc::new(State { ask: Ask::of(Arc::new(Fake::default())), store: Store::at(url), ..State::default() });
            let listed = list(&again).await.expect("listed");
            assert_eq!(listed.iter().map(|listed| (listed.index, listed.state.is_ok())).collect::<Vec<_>>(), [(0, true)]);
            assert_eq!(wait(&again, second, Duration::ZERO).await, Err(none(second)));
            assert_eq!(create(&again, "three".to_string(), To::All, None).await, Ok(2));
            // Read once, by a wait as by a read.
            let Ok(Waited::Answered(answered)) = wait(&again, first, LONG).await else { panic!("not answered") };
            assert_eq!((answered.request.as_str(), answered.response, answered.from), ("one", vec![ContentBlock::text("yes")], alice()));
            assert_eq!(read(&again, first).await, Err(none(first)));
            assert_eq!(read(&state, first).await, Err(none(first)));
            // The other tool's second answer, read by `read`.
            fake.say(1, yes());
            until("the answer kept", async || !state.requests.lock().entries.contains_key(&second)).await;
            assert_eq!(read(&state, second).await.map(|answered| answered.request), Ok("two".to_string()));
            assert_eq!(list(&state).await.map(|listed| listed.len()), Ok(0));
            // No agent made these, so nobody was told of their answers.
            assert!(fake.told.lock().expect("the fake").is_empty());
        });
    }

    #[test]
    fn a_request_that_ends_or_is_refused_is_gone() {
        run(async {
            let Some((state, fake, _)) = state("ended").await else { return };
            // Refused: an error, and no index is drawn.
            *fake.refusal.lock().expect("the fake") = Some("the request would go to nobody".to_string());
            assert_eq!(create(&state, "anyone?".to_string(), To::All, None).await, Err("the request would go to nobody".to_string()));
            assert_eq!(list(&state).await, Ok(Vec::new()));
            // Rule 5: ended while a call waits, the call is told why.
            let index = create(&state, "anyone?".to_string(), To::All, None).await.expect("made");
            assert_eq!(index, 0);
            let waiting = tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } });
            until("a waiter", async || state.requests.lock().entries.get(&index).is_some_and(|entry| entry.waiting == 1)).await;
            fake.say(0, Event::Ended("the connection to the daemon was lost".to_string()));
            assert_eq!(waiting.await.expect("waited"), Err(ended(index, "the connection to the daemon was lost")));
            assert!(state.requests.lock().entries.is_empty());
            // Ended with nobody waiting, it is only gone.
            let index = create(&state, "anyone?".to_string(), To::All, None).await.expect("made");
            fake.say(1, Event::Ended("the daemon let the request go".to_string()));
            until("the request gone", async || state.requests.lock().entries.is_empty()).await;
            assert_eq!(wait(&state, index, LONG).await, Err(none(index)));
            assert_eq!(list(&state).await, Ok(Vec::new()));
        });
    }

    #[test]
    fn an_answer_a_waiter_left_behind_is_kept() {
        run(async {
            let Some((state, fake, _)) = state("left").await else { return };
            let helper: key::Agent = serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent");
            let index = create(&state, "still there?".to_string(), To::All, Some(helper.clone())).await.expect("made");
            // A call that waits is cut off as the answer comes: it is counted, answered, and never handed it.
            let waiting = Waiting { state: state.clone(), index };
            state.requests.lock().entries.get_mut(&index).expect("the request").waiting += 1;
            fake.say(0, yes());
            until("the answer", async || state.requests.lock().entries.get(&index).is_some_and(|entry| matches!(entry.phase, Phase::Answered { .. }))).await;
            drop(waiting);
            // Rule 4: it is kept, and read as any answer nobody waited for.
            until("the answer kept", async || !state.requests.lock().entries.contains_key(&index)).await;
            // And the agent is told, as of any answer no call of its was given.
            until("the agent told", async || !fake.told.lock().expect("the fake").is_empty()).await;
            assert_eq!(*fake.told.lock().expect("the fake"), [(helper, "<Requests>\nRequest 0 has received its response.\n</Requests>".to_string())]);
            assert_eq!(notice(12), "<Requests>\nRequest 12 has received its response.\n</Requests>");
            assert_eq!(read(&state, index).await.map(|answered| answered.response), Ok(vec![ContentBlock::text("yes")]));
            assert_eq!(read(&state, index).await, Err(none(index)));
        });
    }

    #[test]
    fn no_more_than_the_most_are_outgoing() {
        run(async {
            let Some((state, fake, _)) = state("most").await else { return };
            for index in 0..MOST as u64 {
                assert_eq!(create(&state, "one more".to_string(), To::All, None).await, Ok(index));
            }
            // Rule 6.
            assert!(create(&state, "one too many".to_string(), To::All, None).await.expect_err("refused").contains("64 requests are outgoing"));
            assert_eq!(fake.made.lock().expect("the fake").len(), MOST);
            // One answered makes room for one.
            fake.say(0, yes());
            until("the answer kept", async || !state.requests.lock().entries.contains_key(&0)).await;
            assert_eq!(create(&state, "one more".to_string(), To::All, None).await, Ok(MOST as u64));
        });
    }
}
