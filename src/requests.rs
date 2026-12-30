//! The requests this tool has made: the outgoing ones, their waiters,
//! and what becomes of an answer.
//!
//! The rules:
//!
//! 1. **An outgoing request is kept in the database**, with all it
//!    takes to make it again, until it is answered, retracted or ended
//!    for good:
//!    see [`store`](crate::store). While the container lives, it is in
//!    memory too.
//! 2. **A request the civilization lets go is made again.** The civilization keeps
//!    one only while this tool's scope for it is open, so it lets one
//!    go when it stops or the connection to it is lost. The request is
//!    then made again, as it was, under the same index, trying again
//!    after [`FIRST`] and twice as long each time after, [`LAST`] at
//!    most; whoever is waiting for it keeps waiting. As the container
//!    starts, every request kept is made again: [`resume`].
//! 3. **A wait running out ends nothing.** The request stays outgoing,
//!    and may be waited for again.
//! 4. **An answer goes to whoever is waiting, and is then gone.**
//!    Every call waiting for the request when its answer comes is
//!    handed it. Answered, the request is kept no longer.
//! 5. **An answer nobody is waiting for is kept in the database**,
//!    until it is read, once. It is kept too where every call that
//!    waited went before it could be handed the answer. Where the
//!    database cannot be written, the answer stays in memory, for as
//!    long as the container lives. **The agent that made the request
//!    is then sent a message**, [`notice`], since no call of its is
//!    there to be given the answer. A request that no agent made, a
//!    person's through the civilization, is nobody's to tell.
//! 6. **A request ends with no answer only where it is retracted, or
//!    it is refused for good as it is made again**: the authorizer
//!    refuses it, it would go to nobody, or it names one that is no
//!    longer a target. It is then gone, and kept no longer, and whoever
//!    is waiting for it is told why. **With nobody waiting, the agent
//!    that made it is sent a message** that says why, [`farewell`].
//! 7. **A request that takes no answer stands**, made of whoever it
//!    is made of, and is answered by nobody. It is kept, and made
//!    again, as any outgoing request is, and has no answer to wait for
//!    or read.
//! 8. **A request that is outgoing or standing may be retracted**:
//!    [`retract`]. The civilization withdraws it from everyone it is made
//!    of, and nobody can answer it after. One that was answered is not
//!    retracted: its answer is there to read.
//! 9. **At most [`MOST`] are outgoing at once**, of both kinds.
//! 10. **A request is known by its index**, which the database draws,
//!     and no index names two requests: see [`store`](crate::store).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use chrono::{DateTime, Utc};
use diverge_sdk::civilization::creator::Creator;
use diverge_sdk::civilization::endpoints::requests::create::client::request::To;
use diverge_sdk::civilization::key;
use rmcp::model::ContentBlock;
use tokio::sync::{Mutex, MutexGuard, watch};

use crate::ask::{Event, Events, Refused};
use crate::state::Shared;
use crate::store::{self, Answered, Outgoing};

/// How many requests are outgoing at most: rule 9.
pub const MOST: usize = 64;

/// How many times keeping an answer, or forgetting a request, is
/// tried: rules 4 to 6.
const KEPT: u32 = 3;

/// How long a request the civilization let go waits before it is made again:
/// rule 2.
pub const FIRST: Duration = Duration::from_secs(1);

/// How long it waits at most, however many tries failed: rule 2.
pub const LAST: Duration = Duration::from_secs(30);

/// Where an outgoing request has got to.
enum Phase {
    /// Nobody has answered.
    Outgoing,
    /// It takes no answer, and stands: rule 7.
    Standing,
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

/// One request, in memory.
struct Entry {
    /// What was asked.
    request: String,
    /// Whom it was made of.
    to: To,
    /// Whether it takes an answer.
    respondable: bool,
    /// When.
    asked: DateTime<Utc>,
    /// The agent that made it, where an agent did.
    asker: Option<key::Agent>,
    phase: Phase,
    /// How many calls are waiting for it.
    waiting: usize,
    /// Told whenever `phase` changes.
    changed: watch::Sender<()>,
}

impl Entry {
    /// The request, outgoing or standing, waited for by nobody.
    fn new(outgoing: Outgoing) -> Entry {
        let (changed, _) = watch::channel(());
        let Outgoing { request, to, respondable, asker, asked, .. } = outgoing;
        let phase = if respondable { Phase::Outgoing } else { Phase::Standing };
        Entry { request, to, respondable, asked, asker, phase, waiting: 0, changed }
    }

    /// Whether nobody has answered it: it is outgoing or standing.
    fn open(&self) -> bool {
        matches!(self.phase, Phase::Outgoing | Phase::Standing)
    }

    /// The answer, where there is one.
    fn answer(&self, index: u64) -> Option<Answered> {
        let Phase::Answered { response, from, answered, .. } = &self.phase else { return None };
        Some(Answered { index, request: self.request.clone(), asked: self.asked, response: response.clone(), from: from.clone(), answered: *answered })
    }

    /// The answer, handed to a call: rule 4. Nothing where there is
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
}

/// The requests in memory.
#[derive(Default)]
pub struct Requests {
    inner: Mutex<Inner>,
    /// How many requests are being made, and are in `entries` not yet.
    /// Counted up only while `inner` is held, so that the count of what
    /// is outgoing and the count up are one step; counted down by
    /// [`Making`], at any time, which only makes room.
    making: AtomicUsize,
}

impl Requests {
    async fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().await
    }
}

/// A request that is being made: counted as outgoing until it is one,
/// or is not to be. Rule 9.
struct Making<'a>(&'a Requests);

impl Drop for Making<'_> {
    fn drop(&mut self) {
        self.0.making.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A call that is waiting for a request. Let go, it waits no longer,
/// and what nobody waits for any more is dealt with: rules 4 to 6.
struct Waiting {
    state: Shared,
    index: u64,
}

impl Drop for Waiting {
    /// At once where nothing holds the requests, as nearly always;
    /// otherwise as soon as nothing does.
    fn drop(&mut self) {
        let index = self.index;
        let released_now = self.state.requests.inner.try_lock().ok().map(|mut inner| released(&mut inner, index));
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let state = self.state.clone();
        match released_now {
            Some(true) => {
                runtime.spawn(async move { settle(&state, index).await });
            }
            Some(false) => {}
            None => {
                runtime.spawn(async move {
                    let keep = released(&mut *state.requests.lock().await, index);
                    if keep {
                        settle(&state, index).await;
                    }
                });
            }
        }
    }
}

/// One call waits for request `index` no longer, and what nobody waits
/// for any more is dealt with: rules 4 to 6. Whether its answer is to
/// be kept.
fn released(inner: &mut Inner, index: u64) -> bool {
    let Some(entry) = inner.entries.get_mut(&index) else { return false };
    entry.waiting = entry.waiting.saturating_sub(1);
    if entry.waiting > 0 {
        return false;
    }
    match entry.phase {
        Phase::Outgoing | Phase::Standing => false,
        // Rule 5: every call that waited went before it was handed the answer.
        Phase::Answered { handed: false, .. } => true,
        // Rules 4 and 6: everyone that waited was told.
        Phase::Answered { handed: true, .. } | Phase::Ended(_) => {
            inner.entries.remove(&index);
            false
        }
    }
}

/// What a wait came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Waited {
    /// The answer: rule 4.
    Answered(Answered),
    /// No answer yet: rule 3.
    Outgoing,
}

/// Where a listed request has got to.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Nobody has answered it.
    Outgoing,
    /// It takes no answer: rule 7.
    Standing,
    /// It was answered, and is unread: who answered, and when.
    Answered(Creator, DateTime<Utc>),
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
    /// Where it has got to.
    pub state: Status,
}

/// That no request has `index`, and what that may mean: rules 4, 6
/// and 8.
fn none(index: u64) -> String {
    format!("no request has index {index}: none was made with it, its response was read already, it was retracted, or it ended with no answer")
}

/// Why a request that was retracted ended, as whoever waited for it is
/// told: rule 8.
const RETRACTED: &str = "`retract_request` took it back";

/// That request `index` was answered, and so is not retracted: rule 8.
fn answered(index: u64) -> String {
    format!("request {index} was answered: `read_request` reads it")
}

/// That request `index` ended with no answer: rule 6.
fn ended(index: u64, why: &str) -> String {
    format!("request {index} ended with no answer, and is gone: {why}. `create_request` asks again")
}

/// That request `index` takes no answer: rule 7.
fn standing(index: u64) -> String {
    format!("request {index} takes no answer: it can't be waited for or read. `retract_request` takes it back")
}

/// What the agent that made request `index` is sent where its answer
/// came and no call was waiting for it: rule 5.
pub fn notice(index: u64) -> String {
    format!("<Requests>\nRequest {index} has received its response.\n</Requests>")
}

/// What the agent that made request `index` is sent where it ended, for
/// `why`, and no call was waiting for it: rule 6.
pub fn farewell(index: u64, respondable: bool, why: &str) -> String {
    let ended = if respondable { "ended with no answer" } else { "stands no longer" };
    format!("<Requests>\nRequest {index} {ended}: {why}\n</Requests>")
}

/// Make a request of `to`, one that takes an answer where it is
/// `respondable`, for `asker`, the agent that asks for it where one
/// does, and answer its index: rules 1, 7, 9 and 10.
pub async fn create(state: &Shared, request: String, to: To, respondable: bool, asker: Option<key::Agent>) -> Result<u64, String> {
    // Rule 9.
    let _making = {
        let inner = state.requests.lock().await;
        let outgoing = inner.entries.values().filter(|entry| entry.open()).count() + state.requests.making.load(Ordering::SeqCst);
        if outgoing >= MOST {
            return Err(format!("{MOST} requests are outgoing, and no more are at once: wait for one to be answered"));
        }
        state.requests.making.fetch_add(1, Ordering::SeqCst);
        Making(&state.requests)
    };
    // The database is reached before anybody is asked, so that a
    // request is not made that could be given no index.
    let instance = state.store.instance(&state.client).await?;
    let events = state.ask.create(&state.client, request.clone(), to.clone(), respondable).await?;
    // Let go here, the events are too, and the request is taken back.
    let index = store::next(instance).await?;
    // Rule 1: kept before it is followed, so that a container that
    // stops from now on makes it again.
    let outgoing = Outgoing { index, request, to, respondable, asker, asked: Utc::now() };
    store::remember(instance, &outgoing).await?;
    state.requests.lock().await.entries.insert(index, Entry::new(outgoing));
    tokio::spawn(follow(state.clone(), index, events));
    Ok(index)
}

/// Make every outgoing request the database keeps again, each under
/// its own index, as the container starts: rule 2. Each is in memory,
/// outgoing, at once, and is followed once it is made. A database that
/// cannot be read is tried again, as a request is made again.
pub async fn resume(state: Shared) {
    let mut pause = Duration::ZERO;
    let kept = loop {
        tokio::time::sleep(pause).await;
        let read = async { store::outgoing(state.store.instance(&state.client).await?).await };
        match read.await {
            Ok(kept) => break kept,
            Err(_) => pause = (pause * 2).clamp(FIRST, LAST),
        }
    };
    for outgoing in kept {
        let index = outgoing.index;
        state.requests.lock().await.entries.insert(index, Entry::new(outgoing));
        let state = state.clone();
        tokio::spawn(async move {
            if let Some(events) = remake(&state, index, Duration::ZERO).await {
                follow(state, index, events).await;
            }
        });
    }
}

/// Follow a request to its end: rules 2 to 8. One that is retracted
/// is followed no longer, and its events are let go, which takes it
/// back.
async fn follow(state: Shared, index: u64, mut events: Events) {
    let Some(mut changed) = state.requests.lock().await.entries.get(&index).map(|entry| entry.changed.subscribe()) else { return };
    loop {
        let event = tokio::select! {
            event = events.recv() => event.unwrap_or_else(|| Event::Ended("the request was let go".to_string())),
            // Rule 8. An error is the request gone from memory.
            _ = changed.changed() => {
                if state.requests.lock().await.entries.get(&index).is_some_and(Entry::open) {
                    continue;
                }
                return;
            }
        };
        // Whether the answer is to be kept, where there is one.
        let answered = {
            let mut inner = state.requests.lock().await;
            let Some(entry) = inner.entries.get_mut(&index) else { return };
            match event {
                // Rule 7: never taken from anybody, and so passed over.
                Event::Responded { .. } if !entry.respondable => continue,
                Event::Responded { response, from } => {
                    entry.phase = Phase::Answered { response, from, answered: Utc::now(), handed: false };
                    entry.changed.send_replace(());
                    // Rule 4, or rule 5.
                    Some(entry.waiting == 0)
                }
                Event::Ended(_) => None,
            }
        };
        match answered {
            // Rule 2.
            None => match remake(&state, index, FIRST).await {
                Some(again) => events = again,
                None => return,
            },
            Some(keep) => {
                if keep {
                    settle(&state, index).await;
                }
                // Rule 4: answered, it is outgoing no longer.
                forget(&state, index).await;
                return;
            }
        }
    }
}

/// Make request `index` again, as it was first made, until the civilization
/// makes it or refuses it for good, or it is outgoing no longer: rules
/// 2, 6 and 7. The first try is after `pause`, and each try after one
/// that failed waits twice as long as the last, from [`FIRST`] to
/// [`LAST`]. The request made, its events; otherwise nothing.
async fn remake(state: &Shared, index: u64, mut pause: Duration) -> Option<Events> {
    let outgoing = async |state: &Shared| state.requests.lock().await.entries.get(&index).filter(|entry| entry.open()).map(|entry| (entry.request.clone(), entry.to.clone(), entry.respondable));
    loop {
        tokio::time::sleep(pause).await;
        // Gone meanwhile: there is nothing to make.
        let (request, to, respondable) = outgoing(state).await?;
        match state.ask.create(&state.client, request, to, respondable).await {
            // Gone while it was being made, it is let go, and so taken back.
            Ok(events) => return outgoing(state).await.map(|_| events),
            // Rule 6.
            Err(Refused { why, for_good: true }) => {
                end(state, index, why).await;
                return None;
            }
            Err(_) => pause = (pause * 2).clamp(FIRST, LAST),
        }
    }
}

/// End request `index` with no answer, for `why`: rule 6. Whoever is
/// waiting for it is told; with nobody waiting, it is gone at once, and
/// the agent that made it is sent a message.
async fn end(state: &Shared, index: u64, why: String) {
    let untold = {
        let mut inner = state.requests.lock().await;
        match inner.entries.get_mut(&index) {
            Some(entry) if entry.waiting == 0 => inner.entries.remove(&index),
            Some(entry) => {
                entry.phase = Phase::Ended(why.clone());
                entry.changed.send_replace(());
                None
            }
            None => None,
        }
    };
    forget(state, index).await;
    if let Some(Entry { asker: Some(asker), respondable, .. }) = untold {
        let _ = state.ask.tell(&state.client, &asker, farewell(index, respondable, &why)).await;
    }
}

/// Keep request `index` as an outgoing one no longer: rules 4 and 6.
/// Where the database cannot be written, it stays kept, and a
/// container that starts again makes it again.
async fn forget(state: &Shared, index: u64) {
    for attempt in 1..=KEPT {
        let forgotten = async { store::forget(state.store.instance(&state.client).await?, index).await };
        if forgotten.await.is_ok() || attempt == KEPT {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Retract request `index`, which is outgoing or standing: rule 8. It
/// is kept no longer, then taken out of memory, or where calls wait for
/// it, ended, and they are told; its follower lets its events go, and
/// so the civilization withdraws it.
pub async fn retract(state: &Shared, index: u64) -> Result<(), String> {
    let found = state.requests.lock().await.entries.get(&index).map(|entry| match entry.phase {
        Phase::Outgoing | Phase::Standing => Ok(()),
        Phase::Answered { handed: false, .. } => Err(answered(index)),
        // Read, or ended: it is gone.
        Phase::Answered { handed: true, .. } | Phase::Ended(_) => Err(none(index)),
    });
    match found {
        Some(found) => found?,
        // Not in memory: answered and kept, or nothing.
        None => {
            let instance = state.store.instance(&state.client).await?;
            let unread = store::unread(instance).await?;
            return Err(if unread.iter().any(|kept| kept.index == index) { answered(index) } else { none(index) });
        }
    }
    // Forgotten first: where the database cannot be written, nothing is
    // retracted, and the agent is told so.
    store::forget(state.store.instance(&state.client).await?, index).await?;
    let mut inner = state.requests.lock().await;
    let Some(entry) = inner.entries.get_mut(&index) else { return Err(none(index)) };
    match entry.phase {
        Phase::Outgoing | Phase::Standing => {
            if entry.waiting == 0 {
                inner.entries.remove(&index);
            } else {
                entry.phase = Phase::Ended(RETRACTED.to_string());
                entry.changed.send_replace(());
            }
            Ok(())
        }
        // Answered meanwhile.
        Phase::Answered { handed: false, .. } => Err(answered(index)),
        Phase::Answered { handed: true, .. } | Phase::Ended(_) => Err(none(index)),
    }
}

/// Keep the answer to `index` that nobody was handed, and hold it in
/// memory no longer: rule 5.
async fn settle(state: &Shared, index: u64) {
    let found = match state.requests.lock().await.entries.get(&index) {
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
        let mut inner = state.requests.lock().await;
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
    if let Some(asker) = asker {
        let _ = state.ask.tell(&state.client, &asker, notice(index)).await;
    }
}

/// What a look at a request in memory finds.
enum Found {
    /// It is not in memory.
    Nothing,
    /// Its answer, handed over.
    Answer(Answered),
    /// It is outgoing.
    Outgoing,
    /// It takes no answer.
    Standing,
    /// It ended, and why.
    Ended(String),
}

/// Look at request `index` in memory, and take its answer where it
/// has one. `waiting` says the caller is counted among its waiters,
/// and so is not the one to remove it.
fn look(inner: &mut Inner, index: u64, waiting: bool) -> Found {
    let Some(entry) = inner.entries.get_mut(&index) else { return Found::Nothing };
    match &entry.phase {
        Phase::Outgoing => Found::Outgoing,
        Phase::Standing => Found::Standing,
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
/// 3, 4, 6 and 7.
pub async fn wait(state: &Shared, index: u64, limit: Duration) -> Result<Waited, String> {
    // What there is now, and where there is no answer, a place among
    // the request's waiters.
    let found = {
        let mut inner = state.requests.lock().await;
        match look(&mut inner, index, false) {
            Found::Outgoing => {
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
        Ok(Found::Standing) => return Err(standing(index)),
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
        let found = look(&mut *state.requests.lock().await, index, true);
        match found {
            Found::Answer(answered) => return Ok(Waited::Answered(answered)),
            Found::Ended(why) => return Err(ended(index, &why)),
            // Rule 3.
            Found::Outgoing if late => return Ok(Waited::Outgoing),
            Found::Outgoing => {}
            // Never so, for one that was outgoing.
            Found::Standing => return Err(standing(index)),
            Found::Nothing => return kept(state, index).await.map(Waited::Answered),
        }
    }
}

/// Read the answer to request `index`, which is then gone: rules 4
/// and 5. One that is outgoing has none to read, and one that is
/// standing never has: rule 7.
pub async fn read(state: &Shared, index: u64) -> Result<Answered, String> {
    let found = look(&mut *state.requests.lock().await, index, false);
    match found {
        Found::Answer(answered) => Ok(answered),
        Found::Outgoing => Err(format!("request {index} is outgoing: nobody has answered it. `wait_request` waits for its answer")),
        Found::Standing => Err(standing(index)),
        Found::Ended(why) => Err(ended(index, &why)),
        Found::Nothing => kept(state, index).await,
    }
}

/// Every request that is outgoing or standing, and every one that is
/// answered and unread, by index.
pub async fn list(state: &Shared) -> Result<Vec<Listed>, String> {
    let instance = state.store.instance(&state.client).await?;
    let unread = store::unread(instance).await?;
    let mut listed: BTreeMap<u64, Listed> = unread.into_iter().map(|kept| (kept.index, Listed { index: kept.index, request: kept.request, asked: kept.asked, state: Status::Answered(kept.from, kept.answered) })).collect();
    // What memory says of a request is the later word.
    let inner = state.requests.lock().await;
    for (index, entry) in &inner.entries {
        let state = match &entry.phase {
            Phase::Outgoing => Status::Outgoing,
            Phase::Standing => Status::Standing,
            Phase::Answered { from, answered, handed: false, .. } => Status::Answered(from.clone(), *answered),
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

    use chrono::TimeZone as _;
    use serde_json::json;

    use super::*;
    use crate::ask::fake::Fake;
    use crate::ask::{Ask, Event, Refused};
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

    /// The indices of the outgoing requests the database keeps.
    async fn remembered(state: &Shared) -> Vec<u64> {
        let instance = state.store.instance(&state.client).await.expect("the database");
        store::outgoing(instance).await.expect("the outgoing requests").into_iter().map(|outgoing| outgoing.index).collect()
    }

    fn run(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(test);
    }

    #[test]
    fn an_answer_goes_to_whoever_waits_and_is_then_gone() {
        run(async {
            let Some((state, fake, _)) = state("waited").await else { return };
            let index = create(&state, "Deploy to production?".to_string(), To::All, true, None).await.expect("made");
            assert_eq!(index, 0);
            // Rule 1: kept as it is made.
            assert_eq!(remembered(&state).await, [0]);
            // Rule 3: a wait that runs out ends nothing.
            assert_eq!(wait(&state, index, SHORT).await, Ok(Waited::Outgoing));
            assert!(!fake.made.lock().await[0].events.is_closed());
            let listed = list(&state).await.expect("listed");
            assert_eq!((listed.len(), listed[0].index, listed[0].request.as_str(), &listed[0].state), (1, 0, "Deploy to production?", &Status::Outgoing));
            // Rule 4: two calls wait, and both are handed the answer.
            let (one, two) = (tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } }), tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } }));
            until("two waiters", async || state.requests.lock().await.entries.get(&index).is_some_and(|entry| entry.waiting == 2)).await;
            fake.say(0, yes()).await;
            for waited in [one.await.expect("waited"), two.await.expect("waited")] {
                let Ok(Waited::Answered(answered)) = waited else { panic!("{waited:?}") };
                assert_eq!((answered.index, answered.request.as_str(), answered.response, answered.from), (0, "Deploy to production?", vec![ContentBlock::text("yes")], alice()));
            }
            // And it is gone: from the list, from memory, from what is kept, and its answer was never kept.
            assert_eq!(list(&state).await, Ok(Vec::new()));
            until("the request forgotten", async || remembered(&state).await.is_empty()).await;
            assert_eq!(wait(&state, index, Duration::ZERO).await, Err(none(index)));
            assert_eq!(read(&state, index).await, Err(none(index)));
        });
    }

    #[test]
    fn an_answer_nobody_waits_for_is_kept_until_it_is_read() {
        run(async {
            let Some((state, fake, url)) = state("kept").await else { return };
            let first = create(&state, "one".to_string(), To::All, true, None).await.expect("made");
            let second = create(&state, "two".to_string(), To::All, true, None).await.expect("made");
            assert_eq!((first, second), (0, 1));
            // One that is outgoing has no answer to read.
            assert!(read(&state, first).await.expect_err("outgoing").contains("is outgoing"));
            // Rule 5: answered with nobody waiting, it goes to the database and leaves memory.
            fake.say(0, yes()).await;
            until("the answer kept", async || !state.requests.lock().await.entries.contains_key(&first)).await;
            let listed = list(&state).await.expect("listed");
            assert_eq!(listed.iter().map(|listed| (listed.index, matches!(listed.state, Status::Answered(..)))).collect::<Vec<_>>(), [(0, true), (1, false)]);
            until("the answered request forgotten", async || remembered(&state).await == [1]).await;
            // A container that starts again has the answer, makes the outgoing request again under its index, and counts on.
            let made_again = Arc::new(Fake::default());
            let again: Shared = Arc::new(State { ask: Ask::of(made_again.clone()), store: Store::at(url), ..State::default() });
            resume(again.clone()).await;
            until("the request made again", async || made_again.count().await == 1).await;
            assert_eq!(made_again.made.lock().await[0].request, "two");
            let listed = list(&again).await.expect("listed");
            assert_eq!(listed.iter().map(|listed| (listed.index, matches!(listed.state, Status::Answered(..)))).collect::<Vec<_>>(), [(0, true), (1, false)]);
            assert_eq!(wait(&again, second, Duration::ZERO).await, Ok(Waited::Outgoing));
            assert_eq!(create(&again, "three".to_string(), To::All, true, None).await, Ok(2));
            // Read once, by a wait as by a read.
            let Ok(Waited::Answered(answered)) = wait(&again, first, LONG).await else { panic!("not answered") };
            assert_eq!((answered.request.as_str(), answered.response, answered.from), ("one", vec![ContentBlock::text("yes")], alice()));
            assert_eq!(read(&again, first).await, Err(none(first)));
            assert_eq!(read(&state, first).await, Err(none(first)));
            // The other tool's second answer, read by `read`.
            fake.say(1, yes()).await;
            until("the answer kept", async || !state.requests.lock().await.entries.contains_key(&second)).await;
            assert_eq!(read(&state, second).await.map(|answered| answered.request), Ok("two".to_string()));
            assert_eq!(list(&state).await.map(|listed| listed.len()), Ok(0));
            // No agent made these, so nobody was told of their answers.
            assert!(fake.told.lock().await.is_empty());
        });
    }

    #[test]
    fn a_request_the_civilization_lets_go_is_made_again() {
        run(async {
            let Some((state, fake, _)) = state("again").await else { return };
            let to: To = serde_json::from_value(json!({ "only": { "agent_tags": ["oncall"] } })).expect("a request's `to`");
            let index = create(&state, "anyone?".to_string(), to.clone(), true, None).await.expect("made");
            let waiting = tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } });
            until("a waiter", async || state.requests.lock().await.entries.get(&index).is_some_and(|entry| entry.waiting == 1)).await;
            // Rule 2: let go, it is made again as it was, and the call keeps waiting.
            fake.say(0, Event::Ended("the connection to the civilization was lost".to_string())).await;
            until("the request made again", async || fake.count().await == 2).await;
            {
                let made = fake.made.lock().await;
                assert_eq!((made[1].request.as_str(), &made[1].to, made[1].respondable), ("anyone?", &to, true));
            }
            assert!(!waiting.is_finished());
            assert_eq!(remembered(&state).await, [index]);
            // The answer to the request made again is the request's.
            fake.say(1, yes()).await;
            let Ok(Waited::Answered(answered)) = waiting.await.expect("waited") else { panic!("not answered") };
            assert_eq!((answered.index, answered.request.as_str()), (index, "anyone?"));
            until("the request forgotten", async || remembered(&state).await.is_empty()).await;
        });
    }

    #[test]
    fn a_request_that_is_refused_for_good_is_gone() {
        run(async {
            let Some((state, fake, _)) = state("ended").await else { return };
            // Refused: an error, and no index is drawn, and nothing kept.
            fake.refuse(Refused::for_good("the request would go to nobody")).await;
            assert_eq!(create(&state, "anyone?".to_string(), To::All, true, None).await, Err("the request would go to nobody".to_string()));
            assert_eq!(list(&state).await, Ok(Vec::new()));
            assert!(remembered(&state).await.is_empty());
            // Rule 6: let go, and refused for now and then for good as it is made again, a waiting call is told why.
            let index = create(&state, "anyone?".to_string(), To::All, true, None).await.expect("made");
            assert_eq!(index, 0);
            let waiting = tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } });
            until("a waiter", async || state.requests.lock().await.entries.get(&index).is_some_and(|entry| entry.waiting == 1)).await;
            fake.refuse(Refused::for_now("the civilization could not be reached")).await;
            fake.refuse(Refused::for_good("the request would go to nobody")).await;
            fake.say(0, Event::Ended("the civilization let the request go".to_string())).await;
            assert_eq!(waiting.await.expect("waited"), Err(ended(index, "the request would go to nobody")));
            assert!(state.requests.lock().await.entries.is_empty());
            until("the request forgotten", async || remembered(&state).await.is_empty()).await;
            assert_eq!(fake.count().await, 1);
            // The call was told, so no message was sent.
            assert!(fake.told.lock().await.is_empty());
            // With nobody waiting, it is gone, and the agent that made it is told why.
            let helper: key::Agent = serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent");
            let index = create(&state, "anyone?".to_string(), To::All, true, Some(helper.clone())).await.expect("made");
            fake.refuse(Refused::for_good("this tool may ask nobody")).await;
            fake.say(1, Event::Ended("the civilization let the request go".to_string())).await;
            until("the request gone", async || state.requests.lock().await.entries.is_empty()).await;
            assert_eq!(wait(&state, index, LONG).await, Err(none(index)));
            assert_eq!(list(&state).await, Ok(Vec::new()));
            until("the request forgotten", async || remembered(&state).await.is_empty()).await;
            until("the agent told", async || !fake.told.lock().await.is_empty()).await;
            assert_eq!(*fake.told.lock().await, [(helper, format!("<Requests>\nRequest {index} ended with no answer: this tool may ask nobody\n</Requests>"))]);
            assert_eq!(farewell(4, false, "gone"), "<Requests>\nRequest 4 stands no longer: gone\n</Requests>");
        });
    }

    #[test]
    fn a_request_made_again_is_held_to_the_targets_again() {
        run(async {
            let Some((state, fake, _)) = crate::state::limited("held", json!({ "accounts": { "identities": [], "tags": [] }, "agents": { "instances": [], "tags": ["oncall"] }, "tools": { "instances": [], "tags": [] } })).await else { return };
            let agent = |tags: &[&str]| crate::ask::Named { name: None, template: "9f2c".to_string(), index: 3, tags: tags.iter().map(|tag| tag.to_string()).collect() };
            *fake.agents.lock().await = vec![agent(&["oncall"])];
            let to: To = serde_json::from_value(json!({ "only": { "agents": [{ "template": "9f2c", "index": 3 }] } })).expect("a request's `to`");
            let index = create(&state, "still on call?".to_string(), to, true, None).await.expect("made");
            let everyone = create(&state, "anyone?".to_string(), To::All, true, None).await.expect("made");
            assert_eq!(serde_json::to_value(&fake.made.lock().await[1].to).expect("JSON"), json!({ "only": { "agent_tags": ["oncall"] } }));
            // It carries the tag no longer, so it is no target, and is not asked again.
            *fake.agents.lock().await = vec![agent(&[])];
            fake.say(0, Event::Ended("the civilization let the request go".to_string())).await;
            until("the request gone", async || !state.requests.lock().await.entries.contains_key(&index)).await;
            assert_eq!(fake.count().await, 2);
            // The one of every target is made again, of the targets.
            fake.say(1, Event::Ended("the civilization let the request go".to_string())).await;
            until("the request made again", async || fake.count().await == 3).await;
            assert!(state.requests.lock().await.entries.contains_key(&everyone));
            assert_eq!(serde_json::to_value(&fake.made.lock().await[2].to).expect("JSON"), json!({ "only": { "agent_tags": ["oncall"] } }));
        });
    }

    #[test]
    fn a_request_that_takes_no_answer_stands() {
        run(async {
            let Some((state, fake, _)) = state("standing").await else { return };
            let index = create(&state, "The deploy is at noon.".to_string(), To::All, false, None).await.expect("made");
            assert!(!fake.made.lock().await[0].respondable);
            // Kept as any outgoing request is, as one that takes no answer.
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!(store::outgoing(instance).await.map(|kept| kept.iter().map(|kept| (kept.index, kept.respondable)).collect::<Vec<_>>()), Ok(vec![(index, false)]));
            // Rule 7: nothing to wait for, and nothing to read.
            assert_eq!(wait(&state, index, LONG).await, Err(standing(index)));
            assert_eq!(read(&state, index).await, Err(standing(index)));
            assert_eq!(state.requests.lock().await.entries.get(&index).map(|entry| entry.waiting), Some(0));
            let asked = state.requests.lock().await.entries[&index].asked;
            assert_eq!(list(&state).await, Ok(vec![Listed { index, request: "The deploy is at noon.".to_string(), asked, state: Status::Standing }]));
            // An answer, which the civilization never takes, is passed over.
            fake.say(0, yes()).await;
            tokio::time::sleep(SHORT).await;
            assert!(matches!(state.requests.lock().await.entries[&index].phase, Phase::Standing));
            // Rule 2: let go, it is made again, as one that takes no answer.
            fake.say(0, Event::Ended("the civilization let the request go".to_string())).await;
            until("the request made again", async || fake.count().await == 2).await;
            assert!(!fake.made.lock().await[1].respondable);
            assert!(matches!(state.requests.lock().await.entries[&index].phase, Phase::Standing));
            assert_eq!(remembered(&state).await, [index]);
        });
    }

    #[test]
    fn a_request_retracted_is_taken_back_and_gone() {
        run(async {
            let Some((state, fake, _)) = state("retracted").await else { return };
            let closed = async |at: usize| fake.made.lock().await[at].events.is_closed();
            // Rule 8: an outgoing request, while a call waits for it: the call is told, and the civilization withdraws it.
            let index = create(&state, "anyone?".to_string(), To::All, true, None).await.expect("made");
            let waiting = tokio::spawn({ let state = state.clone(); async move { wait(&state, index, LONG).await } });
            until("a waiter", async || state.requests.lock().await.entries.get(&index).is_some_and(|entry| entry.waiting == 1)).await;
            assert_eq!(retract(&state, index).await, Ok(()));
            assert_eq!(waiting.await.expect("waited"), Err(ended(index, RETRACTED)));
            until("the request taken back", async || closed(0).await).await;
            assert!(state.requests.lock().await.entries.is_empty());
            assert!(remembered(&state).await.is_empty());
            assert_eq!(retract(&state, index).await, Err(none(index)));
            // A standing request, with nobody waiting: gone at once.
            let index = create(&state, "The deploy is at noon.".to_string(), To::All, false, None).await.expect("made");
            assert_eq!(retract(&state, index).await, Ok(()));
            until("the request taken back", async || closed(1).await).await;
            assert_eq!(list(&state).await, Ok(Vec::new()));
            assert!(remembered(&state).await.is_empty());
            // One the civilization let go is not made again once it is retracted.
            let index = create(&state, "still there?".to_string(), To::All, true, None).await.expect("made");
            fake.say(2, Event::Ended("the civilization let the request go".to_string())).await;
            assert_eq!(retract(&state, index).await, Ok(()));
            tokio::time::sleep(FIRST + Duration::from_millis(500)).await;
            assert_eq!(fake.count().await, 3);
            // One that was answered is not retracted, in memory or kept, and is read as ever.
            let index = create(&state, "ready?".to_string(), To::All, true, None).await.expect("made");
            fake.say(3, yes()).await;
            until("the answer kept", async || !state.requests.lock().await.entries.contains_key(&index)).await;
            assert_eq!(retract(&state, index).await, Err(answered(index)));
            assert!(answered(index).contains("`read_request` reads it"));
            assert_eq!(read(&state, index).await.map(|answered| answered.request), Ok("ready?".to_string()));
            assert_eq!(retract(&state, 99).await, Err(none(99)));
        });
    }

    #[test]
    fn the_requests_kept_are_made_again_as_the_container_starts() {
        run(async {
            let Some((first, refusing, url)) = state("resumed").await else { return };
            let helper: key::Agent = serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent");
            let asked = Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).single().expect("a time");
            let remember = async |state: &Shared, index: u64, request: &str, asker: Option<key::Agent>| {
                let instance = state.store.instance(&state.client).await.expect("the database");
                store::remember(instance, &Outgoing { index, request: request.to_string(), to: To::All, respondable: true, asker, asked }).await.expect("kept");
            };
            // Rule 6: one the civilization refuses for good as the container starts is gone, and forgotten.
            remember(&first, 3, "refused", None).await;
            refusing.refuse(Refused::for_good("the request would go to nobody")).await;
            resume(first.clone()).await;
            until("the refused one gone", async || remembered(&first).await.is_empty()).await;
            assert!(first.requests.lock().await.entries.is_empty());
            assert_eq!(refusing.count().await, 0);
            // Rule 2: the next start makes the one kept again, under its index.
            let fake = Arc::new(Fake::default());
            let state: Shared = Arc::new(State { ask: Ask::of(fake.clone()), store: Store::at(url), ..State::default() });
            remember(&state, 5, "kept", Some(helper.clone())).await;
            resume(state.clone()).await;
            until("the request made again", async || fake.count().await == 1).await;
            assert_eq!(fake.made.lock().await[0].request, "kept");
            let listed = list(&state).await.expect("listed");
            assert_eq!(listed.iter().map(|listed| (listed.index, listed.request.as_str(), listed.asked == asked)).collect::<Vec<_>>(), [(5, "kept", true)]);
            // Answered with nobody waiting, it is kept as any answer is, and the agent that asked is told.
            fake.say(0, yes()).await;
            until("the agent told", async || !fake.told.lock().await.is_empty()).await;
            assert_eq!(*fake.told.lock().await, [(helper, notice(5))]);
            until("the request forgotten", async || remembered(&state).await.is_empty()).await;
            assert_eq!(read(&state, 5).await.map(|answered| answered.request), Ok("kept".to_string()));
        });
    }

    #[test]
    fn an_answer_a_waiter_left_behind_is_kept() {
        run(async {
            let Some((state, fake, _)) = state("left").await else { return };
            let helper: key::Agent = serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent");
            let index = create(&state, "still there?".to_string(), To::All, true, Some(helper.clone())).await.expect("made");
            // A call that waits is cut off as the answer comes: it is counted, answered, and never handed it.
            let waiting = Waiting { state: state.clone(), index };
            state.requests.lock().await.entries.get_mut(&index).expect("the request").waiting += 1;
            fake.say(0, yes()).await;
            until("the answer", async || state.requests.lock().await.entries.get(&index).is_some_and(|entry| matches!(entry.phase, Phase::Answered { .. }))).await;
            drop(waiting);
            // Rule 5: it is kept, and read as any answer nobody waited for.
            until("the answer kept", async || !state.requests.lock().await.entries.contains_key(&index)).await;
            // And the agent is told, as of any answer no call of its was given.
            until("the agent told", async || !fake.told.lock().await.is_empty()).await;
            assert_eq!(*fake.told.lock().await, [(helper, "<Requests>\nRequest 0 has received its response.\n</Requests>".to_string())]);
            assert_eq!(notice(12), "<Requests>\nRequest 12 has received its response.\n</Requests>");
            assert_eq!(read(&state, index).await.map(|answered| answered.response), Ok(vec![ContentBlock::text("yes")]));
            assert_eq!(read(&state, index).await, Err(none(index)));
        });
    }

    #[test]
    fn no_more_than_the_most_are_outgoing() {
        run(async {
            let Some((state, fake, _)) = state("most").await else { return };
            // Of both kinds.
            for index in 0..MOST as u64 {
                assert_eq!(create(&state, "one more".to_string(), To::All, index % 2 == 0, None).await, Ok(index));
            }
            // Rule 9.
            assert!(create(&state, "one too many".to_string(), To::All, true, None).await.expect_err("refused").contains("64 requests are outgoing"));
            assert_eq!(fake.made.lock().await.len(), MOST);
            // One answered makes room for one.
            fake.say(0, yes()).await;
            until("the answer kept", async || !state.requests.lock().await.entries.contains_key(&0)).await;
            assert_eq!(create(&state, "one more".to_string(), To::All, true, None).await, Ok(MOST as u64));
        });
    }
}
