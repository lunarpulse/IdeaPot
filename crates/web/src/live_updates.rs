// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Notifications invalidate views; only reflected server reads supply content.
use core::future::Future;
use dioxus::prelude::*;
use ideapot_wire::{ChangeKind, ChangeNotificationWire, ReflectedReadWire};
use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Poll, Waker};

#[derive(Clone, Copy)]
pub(crate) struct LiveState {
    pub notification: Signal<Option<ChangeNotificationWire>>,
    /// Counts the resets: a notification that resets protected state
    /// (an access recheck, an unknown kind or version), a frame that cannot
    /// be read and a closed connection. Every read that follows a minimum
    /// reads again with it (see [`Minimum`]).
    pub epoch: Signal<u64>,
    pub applied: Signal<Option<String>>,
}
impl LiveState {
    pub fn minimum(&self, topic: Option<&str>, kinds: &[ChangeKind]) -> Option<String> {
        let notification = self.notification.read();
        let notification = notification.as_ref()?;
        let global = matches!(
            notification.kind,
            ChangeKind::Resync | ChangeKind::AccessRecheck | ChangeKind::Unknown
        );
        let same_topic = topic.is_none_or(|topic| {
            notification
                .topic_id
                .is_some_and(|id| id.to_string() == topic)
        });
        (global || (same_topic && kinds.contains(&notification.kind)))
            .then(|| notification.cursor.clone())
    }
}

/// What a read follows of the live connection: the latest applicable
/// cursor and the reset generation ([`LiveState::epoch`]). A reset changes
/// the generation whether or not a notification came with it (an unreadable
/// frame and a closed connection carry none), so a read that depends on the
/// memo reads again for it, once, at the same cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Minimum {
    /// The latest applicable cursor, the minimum a read must reflect.
    pub(crate) cursor: Option<String>,
    /// The resets seen so far.
    pub(crate) reset: u64,
}

/// Retain the latest applicable minimum across unrelated notifications. The
/// memo also prevents those unrelated changes from restarting pending reads.
/// It follows the resets too, so every read that follows it reads again for
/// one; a read that needs only the cursor reads `.cursor` of the memo.
pub(crate) fn use_minimum(topic: Option<String>, kinds: &'static [ChangeKind]) -> Memo<Minimum> {
    let live = use_context::<LiveState>();
    // The topic the cursor was retained for and the cursor. The hook owns it:
    // the memo's closure is replaced with every render of the component, so
    // anything the closure holds itself is lost with the next render.
    let retained = use_hook({
        let topic = topic.clone();
        move || std::rc::Rc::new(std::cell::RefCell::new((topic, None::<String>)))
    });
    use_memo(use_reactive!(|topic| {
        let mut kept = retained.borrow_mut();
        if kept.0 != topic {
            *kept = (topic.clone(), None);
        }
        if let Some(minimum) = live.minimum(topic.as_deref(), kinds) {
            kept.1 = Some(minimum);
        }
        Minimum {
            cursor: kept.1.clone(),
            reset: *live.epoch.read(),
        }
    }))
}

/// The cursor of [`use_minimum`] alone: a reset does not change it, so what
/// follows it is not started again by one.
pub(crate) fn use_minimum_cursor(
    topic: Option<String>,
    kinds: &'static [ChangeKind],
) -> Memo<Option<String>> {
    let minimum = use_minimum(topic, kinds);
    use_memo(move || minimum().cursor)
}

#[cfg(feature = "server")]
pub(crate) fn reflected<T>(
    value: T,
    position: ideapot_kernel::LedgerPosition,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<T>, ServerFnError> {
    let codec = crate::app_state::app_state().cursor.as_ref();
    let minimum = minimum
        .as_deref()
        .map(|token| codec.decode(token))
        .transpose()
        .map_err(|_| crate::refusal::unavailable())?;
    if minimum.is_some_and(|minimum| position < minimum) {
        return Ok(ReflectedReadWire::Pending);
    }
    let cursor = codec
        .encode(position)
        .map_err(|_| crate::refusal::unavailable())?;
    Ok(ReflectedReadWire::Ready { value, cursor })
}

#[cfg(any(feature = "web", test))]
const PENDING_RETRY_MS: u32 = 250;

pub(crate) async fn read_reflected<T, F, Fut>(read: F) -> Result<(T, String), ServerFnError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>>,
{
    #[cfg(feature = "web")]
    return retry_until_reflected(read, || {
        gloo_timers::future::TimeoutFuture::new(PENDING_RETRY_MS)
    })
    .await;
    #[cfg(not(feature = "web"))]
    {
        let mut read = read;
        match read().await? {
            ReflectedReadWire::Ready { value, cursor } => Ok((value, cursor)),
            ReflectedReadWire::Pending => Err(crate::refusal::refused(
                ideapot_wire::MessageCodeWire::ReflectionPending,
            )),
        }
    }
}

/// How long a live read's first request waits at most for the live
/// connection's first frame (see [`Flight`]). The frame usually comes within
/// a fraction of a second; a stream that cannot open, keeps reconnecting or
/// stays silent would otherwise leave the read loading for good.
pub(crate) const FIRST_FRAME_WAIT_MS: u32 = 3_000;

/// Where one screen read's requests stand (single flight). A request that
/// the screen no longer waits for still holds one of the browser's few
/// connections to the host until the server answers it, so at most one
/// request of the read is on the wire at a time; every reason to read that
/// comes meanwhile (a live change, a reset, a confirmed record, Read again)
/// makes one request after it, with the newest minimum. A read that waits
/// briefly before it asks measures the wait from the first reason no request
/// has taken yet, so reasons that keep coming never put it off. Where the
/// page has a live connection that has not spoken yet, the first request
/// waits for its first frame or [`FIRST_FRAME_WAIT_MS`], whichever comes
/// first. Times are the page clock's milliseconds.
#[derive(Debug, Default)]
pub(crate) struct Flight {
    /// A request is on the wire and has not been answered.
    busy: bool,
    /// When the first reason came that no request has taken yet.
    due_since: Option<f64>,
    /// A request has been sent.
    started: bool,
    /// When the first request stops waiting for the live connection.
    first_frame_until: Option<f64>,
}

/// What a read does next under its [`Flight`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FlightStep {
    /// Wait until this time, then ask again.
    Until(f64),
    /// Wait until the request on the wire is answered, then ask again.
    Busy,
    /// Send the request now.
    Send,
}

impl Flight {
    /// A reason to read came at `now`.
    pub(crate) fn asked(&mut self, now: f64) {
        self.due_since.get_or_insert(now);
    }

    /// What a read asked for does at `now`: it waits `pause` after the first
    /// reason no request has taken; `spoken` says that the live connection
    /// has spoken or that there is none to wait for.
    pub(crate) fn step(&mut self, now: f64, pause: f64, spoken: bool) -> FlightStep {
        if !self.started && !spoken {
            let until = *self
                .first_frame_until
                .get_or_insert(now + f64::from(FIRST_FRAME_WAIT_MS));
            if now < until {
                return FlightStep::Until(until);
            }
        }
        if self.busy {
            return FlightStep::Busy;
        }
        let until = self.due_since.unwrap_or(now) + pause;
        if now < until {
            return FlightStep::Until(until);
        }
        FlightStep::Send
    }

    /// The request is sent: it takes every reason that came so far.
    pub(crate) fn send(&mut self) {
        self.busy = true;
        self.started = true;
        self.due_since = None;
    }

    /// The request on the wire has its answer.
    pub(crate) fn settled(&mut self) {
        self.busy = false;
    }
}

#[derive(Default)]
struct FlightState {
    flight: Flight,
    /// The reads waiting for the request on the wire to be answered.
    waiting: Vec<(usize, Waker)>,
    next_waiter: usize,
}

/// The registration belongs to the waiting future, not to the wire request.
/// A restarted read removes its waker even if that request never answers.
struct WaitForAnswer<'a> {
    state: &'a RefCell<FlightState>,
    id: Option<usize>,
}

impl Future for WaitForAnswer<'_> {
    type Output = ();

    fn poll(mut self: std::pin::Pin<&mut Self>, context: &mut std::task::Context<'_>) -> Poll<()> {
        let mut state = self.state.borrow_mut();
        if !state.flight.busy {
            return Poll::Ready(());
        }
        if let Some((_, waker)) = self
            .id
            .and_then(|id| state.waiting.iter_mut().find(|(key, _)| *key == id))
        {
            waker.clone_from(context.waker());
            return Poll::Pending;
        }
        let id = state.next_waiter;
        state.next_waiter += 1;
        state.waiting.push((id, context.waker().clone()));
        self.id = Some(id);
        Poll::Pending
    }
}

impl Drop for WaitForAnswer<'_> {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            let mut state = self.state.borrow_mut();
            if let Some(index) = state.waiting.iter().position(|(key, _)| *key == id) {
                state.waiting.swap_remove(index);
            }
        }
    }
}

/// One answer of a request, handed from the task that sent it to the read.
struct Delivery<T> {
    answer: Option<Result<ReflectedReadWire<T>, ServerFnError>>,
    waiting: Option<Waker>,
}

/// One screen read's [`Flight`], kept by its hook ([`use_read_flight`]).
#[derive(Clone)]
pub(crate) struct ReadFlight {
    state: Rc<RefCell<FlightState>>,
    live: LiveState,
    /// The page has a live connection whose first frame the first request
    /// waits for: in the browser, for a signed-in person (`AppLayout`).
    connected: bool,
}

/// The [`ReadFlight`] of the calling hook.
pub(crate) fn use_read_flight() -> ReadFlight {
    let live = use_context::<LiveState>();
    let signed_in = try_use_context::<Option<ideapot_wire::SignedInWire>>()
        .flatten()
        .is_some();
    let state = use_hook(|| Rc::new(RefCell::new(FlightState::default())));
    ReadFlight {
        state,
        live,
        connected: cfg!(feature = "web") && signed_in,
    }
}

impl ReadFlight {
    /// One read of the screen under the [`Flight`], `pause_ms` after the
    /// first reason it has not answered. Each wire attempt runs in its own
    /// task, so dropping a read leaves its current request on the wire
    /// until the server answers. Only the waiting read can retry a Pending
    /// answer; a replaced run can neither publish its answer nor retry.
    /// An answer sent before a reset is not returned either.
    pub(crate) async fn read<T, F, Fut>(
        &self,
        pause_ms: u32,
        mut fetch: F,
    ) -> Result<(T, String), ServerFnError>
    where
        T: 'static,
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>> + 'static,
    {
        let live = self.live;
        let spoken =
            !self.connected || live.notification.peek().is_some() || *live.epoch.peek() > 0;
        self.state.borrow_mut().flight.asked(now_ms());
        let mut pause = f64::from(pause_ms);
        loop {
            let mut now = now_ms();
            loop {
                let step = self.state.borrow_mut().flight.step(now, pause, spoken);
                match step {
                    FlightStep::Until(until) => {
                        sleep_until(until).await;
                        now = now_ms().max(until);
                    }
                    FlightStep::Busy => {
                        WaitForAnswer {
                            state: &self.state,
                            id: None,
                        }
                        .await;
                        now = now_ms().max(now);
                    }
                    FlightStep::Send => break,
                }
            }
            self.state.borrow_mut().flight.send();
            let reset = *live.epoch.peek();
            let answer = self.attempt(fetch()).await;
            if *live.epoch.peek() == reset {
                match answer? {
                    ReflectedReadWire::Ready { value, cursor } => return Ok((value, cursor)),
                    ReflectedReadWire::Pending => {
                        wait_to_retry().await?;
                        if *live.epoch.peek() == reset {
                            // Polling for reflection is not a fresh reason
                            // to read and does not start another batch wait.
                            pause = 0.0;
                            continue;
                        }
                    }
                }
            }
            pause = f64::from(pause_ms);
            self.state.borrow_mut().flight.asked(now_ms());
        }
    }

    /// Sends exactly one request. The task owns the flight slot, but not
    /// the delivery: dropping the read also drops its answer waker.
    async fn attempt<T, Fut>(&self, request: Fut) -> Result<ReflectedReadWire<T>, ServerFnError>
    where
        T: 'static,
        Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>> + 'static,
    {
        let delivery = Rc::new(RefCell::new(Delivery {
            answer: None,
            waiting: None,
        }));
        spawn({
            let state = self.state.clone();
            let delivery = Rc::downgrade(&delivery);
            async move {
                let answer = request.await;
                let waiting = {
                    let mut state = state.borrow_mut();
                    state.flight.settled();
                    std::mem::take(&mut state.waiting)
                };
                for (_, waker) in waiting {
                    waker.wake();
                }
                if let Some(delivery) = delivery.upgrade() {
                    let waiting = {
                        let mut delivery = delivery.borrow_mut();
                        delivery.answer = Some(answer);
                        delivery.waiting.take()
                    };
                    if let Some(waker) = waiting {
                        waker.wake();
                    }
                }
            }
        });
        std::future::poll_fn(|context| {
            let mut delivery = delivery.borrow_mut();
            match delivery.answer.take() {
                Some(answer) => Poll::Ready(answer),
                None => {
                    delivery.waiting = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await
    }
}

async fn wait_to_retry() -> Result<(), ServerFnError> {
    #[cfg(feature = "web")]
    {
        sleep_until(now_ms() + f64::from(PENDING_RETRY_MS)).await;
        Ok(())
    }
    #[cfg(not(feature = "web"))]
    {
        #[cfg(test)]
        if test_clock::installed() {
            sleep_until(now_ms() + f64::from(PENDING_RETRY_MS)).await;
            return Ok(());
        }
        Err(crate::refusal::refused(
            ideapot_wire::MessageCodeWire::ReflectionPending,
        ))
    }
}

/// The page clock, in milliseconds: the browser's; elsewhere it stands
/// still (and no read waits), but in the tests that move it by hand.
fn now_ms() -> f64 {
    #[cfg(feature = "web")]
    return js_sys::Date::now();
    #[cfg(all(test, not(feature = "web")))]
    return test_clock::now();
    #[cfg(not(any(feature = "web", test)))]
    0.0
}

/// Waits until the page clock reads `until` (see [`now_ms`]).
async fn sleep_until(until: f64) {
    #[cfg(feature = "web")]
    {
        let wait = (until - now_ms()).max(0.0);
        // A wait is a few seconds at most.
        gloo_timers::future::TimeoutFuture::new(wait.ceil() as u32).await;
    }
    #[cfg(all(test, not(feature = "web")))]
    test_clock::until(until).await;
    #[cfg(not(any(feature = "web", test)))]
    let _ = until;
}

/// The page clock of the tests: it stands still, and no read waits, until a
/// test installs one that it moves by hand.
#[cfg(all(test, not(feature = "web")))]
pub(crate) mod test_clock {
    use std::cell::RefCell;
    use std::task::{Poll, Waker};

    #[derive(Default)]
    struct Clock {
        now: f64,
        waiting: Vec<Waker>,
    }

    thread_local! {
        static CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
    }

    /// From now on the reads of this thread wait on a clock at 0 that only
    /// [`advance`] moves.
    pub(crate) fn install() {
        CLOCK.with(|clock| *clock.borrow_mut() = Some(Clock::default()));
    }

    pub(super) fn installed() -> bool {
        CLOCK.with(|clock| clock.borrow().is_some())
    }

    /// Moves the clock `ms` on and ends the waits that are over.
    pub(crate) fn advance(ms: f64) {
        let waiting = CLOCK.with(|clock| {
            let mut clock = clock.borrow_mut();
            let clock = clock.as_mut().expect("the test installed a clock");
            clock.now += ms;
            std::mem::take(&mut clock.waiting)
        });
        waiting.into_iter().for_each(Waker::wake);
    }

    pub(super) fn now() -> f64 {
        CLOCK.with(|clock| clock.borrow().as_ref().map_or(0.0, |clock| clock.now))
    }

    pub(super) async fn until(time: f64) {
        std::future::poll_fn(|context| {
            CLOCK.with(|clock| match clock.borrow_mut().as_mut() {
                Some(clock) if clock.now < time => {
                    clock.waiting.push(context.waker().clone());
                    Poll::Pending
                }
                _ => Poll::Ready(()),
            })
        })
        .await;
    }
}

/// Reflected reads a test holds back, by name: each request is recorded with
/// its minimum and answered when the test says so, in order; request `n`
/// reflects `rn`.
#[cfg(all(test, feature = "server"))]
pub(crate) mod held_reads {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Held {
        sent: Vec<Option<String>>,
        answered: usize,
        overrides: BTreeMap<usize, Option<ideapot_wire::MessageCodeWire>>,
        waiting: Vec<Waker>,
    }

    thread_local! {
        static HELD: RefCell<BTreeMap<&'static str, Rc<RefCell<Held>>>> =
            RefCell::default();
    }

    fn held(name: &'static str) -> Rc<RefCell<Held>> {
        HELD.with(|held| held.borrow_mut().entry(name).or_default().clone())
    }

    /// The request of read `name` with `minimum`; request `n` answers
    /// `value(n)`.
    pub(crate) fn read<T>(
        name: &'static str,
        minimum: Option<String>,
        value: fn(usize) -> T,
    ) -> impl Future<Output = Result<ReflectedReadWire<T>, ServerFnError>> {
        let held = held(name);
        let number = {
            let mut held = held.borrow_mut();
            held.sent.push(minimum);
            held.sent.len() - 1
        };
        std::future::poll_fn(move |context| {
            let mut held = held.borrow_mut();
            if held.answered > number {
                if let Some(error) = held.overrides.get(&number) {
                    return Poll::Ready(match error {
                        Some(code) => Err(crate::refusal::refused(*code)),
                        None => Ok(ReflectedReadWire::Pending),
                    });
                }
                Poll::Ready(Ok(ReflectedReadWire::Ready {
                    value: value(number),
                    cursor: format!("r{number}"),
                }))
            } else {
                held.waiting.push(context.waker().clone());
                Poll::Pending
            }
        })
    }

    /// Answers the oldest request of read `name` not answered yet.
    pub(crate) fn answer(name: &'static str) {
        settle(name, None);
    }

    /// Answers the oldest request without reflecting its minimum.
    pub(super) fn pending(name: &'static str) {
        settle(name, Some(None));
    }

    /// Fails the oldest request of `name` with a refusal of `code`.
    pub(crate) fn fail(name: &'static str, code: ideapot_wire::MessageCodeWire) {
        settle(name, Some(Some(code)));
    }

    fn settle(name: &'static str, outcome: Option<Option<ideapot_wire::MessageCodeWire>>) {
        let held = held(name);
        let waiting = {
            let mut held = held.borrow_mut();
            assert!(held.answered < held.sent.len(), "a request of {name} waits");
            if let Some(outcome) = outcome {
                let number = held.answered;
                held.overrides.insert(number, outcome);
            }
            held.answered += 1;
            std::mem::take(&mut held.waiting)
        };
        waiting.into_iter().for_each(Waker::wake);
    }

    /// The minimum of every request of read `name` so far.
    pub(crate) fn sent(name: &'static str) -> Vec<Option<String>> {
        held(name).borrow().sent.clone()
    }

    /// The requests of read `name` sent and not answered.
    pub(crate) fn on_the_wire(name: &'static str) -> usize {
        let held = held(name);
        let held = held.borrow();
        held.sent.len() - held.answered
    }

    /// Runs the page's tasks and renders until nothing is left to do.
    pub(crate) async fn drive(dom: &mut VirtualDom) {
        for _ in 0..12 {
            tokio::select! {
                biased;
                () = dom.wait_for_work() => {}
                () = tokio::task::yield_now() => {}
            }
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    /// A live state of its own for a test page.
    pub(crate) fn live_state() -> LiveState {
        LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        }
    }

    /// The live connection brings a frame of `kind` about `topic` at
    /// `cursor`.
    pub(crate) fn notify(
        dom: &mut VirtualDom,
        live: LiveState,
        kind: ChangeKind,
        topic: ideapot_kernel::Uuid,
        cursor: &str,
    ) {
        dom.in_runtime(|| {
            let mut notification = live.notification;
            notification.set(Some(ChangeNotificationWire {
                schema_version: 1,
                kind,
                topic_id: Some(topic),
                cursor: cursor.to_owned(),
            }));
        });
    }

    /// A reset of the live connection (an access recheck).
    pub(crate) fn reset(dom: &mut VirtualDom, live: LiveState) {
        dom.in_runtime(|| {
            let (mut applied, mut epoch) = (live.applied, live.epoch);
            applied.set(None);
            epoch += 1;
        });
    }
}

/// Repeats a read until it reflects its minimum; a pending result never yields content.
#[cfg(any(feature = "web", test))]
async fn retry_until_reflected<T, F, Fut, P, PFut>(
    mut read: F,
    mut pause: P,
) -> Result<(T, String), ServerFnError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>>,
    P: FnMut() -> PFut,
    PFut: Future<Output = ()>,
{
    loop {
        match read().await? {
            ReflectedReadWire::Ready { value, cursor } => return Ok((value, cursor)),
            ReflectedReadWire::Pending => pause().await,
        }
    }
}

/// Unreadable, unknown-version and unknown-kind notifications reset protected
/// state exactly like an access recheck; an unknown version carries no topic.
#[cfg(any(feature = "web", test))]
fn classify_notification(
    parsed: Option<ChangeNotificationWire>,
) -> (Option<ChangeNotificationWire>, bool) {
    let mut parsed = parsed;
    if let Some(notification) = parsed.as_mut() {
        if notification.schema_version != 1 {
            notification.kind = ChangeKind::Unknown;
            notification.topic_id = None;
        }
    }
    let reset = parsed.as_ref().is_none_or(|notification| {
        matches!(
            notification.kind,
            ChangeKind::AccessRecheck | ChangeKind::Unknown
        )
    });
    (parsed, reset)
}

#[component]
pub(crate) fn LiveConnection() -> Element {
    #[cfg(feature = "web")]
    {
        use wasm_bindgen::{closure::Closure, JsCast};
        let mut live = use_context::<LiveState>();
        let connection = use_hook(move || {
            let Ok(source) = web_sys::EventSource::new("/api/events") else {
                return Rc::new(None);
            };
            let handler = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |event: web_sys::MessageEvent| {
                    let (parsed, reset) =
                        classify_notification(event.data().as_string().and_then(|data| {
                            serde_json::from_str::<ChangeNotificationWire>(&data).ok()
                        }));
                    if reset {
                        // Every protected read reads again (the minimum
                        // follows the epoch); a refusal of one clears the
                        // frame's drafts, selections and previews.
                        live.applied.set(None);
                        live.epoch += 1;
                    }
                    live.notification.set(parsed);
                },
            );
            let error_handler = {
                let mut live = live;
                let source = source.clone();
                Closure::<dyn FnMut(web_sys::Event)>::new(move |_error| {
                    // A closed EventSource no longer reconnects: the session
                    // endpoint refuses authentication, so protected UI must
                    // not keep the last authorized state rendered.
                    if source.ready_state() == web_sys::EventSource::CLOSED {
                        live.applied.set(None);
                        live.epoch += 1;
                    }
                })
            };
            if source
                .add_event_listener_with_callback("change", handler.as_ref().unchecked_ref())
                .is_err()
            {
                source.close();
                return Rc::new(None);
            }
            if source
                .add_event_listener_with_callback("error", error_handler.as_ref().unchecked_ref())
                .is_err()
            {
                source.close();
                return Rc::new(None);
            }
            Rc::new(Some((source, handler, error_handler)))
        });
        use_drop(move || {
            if let Some((source, handler, error_handler)) = connection.as_ref() {
                let _ = source.remove_event_listener_with_callback(
                    "change",
                    handler.as_ref().unchecked_ref(),
                );
                let _ = source.remove_event_listener_with_callback(
                    "error",
                    error_handler.as_ref().unchecked_ref(),
                );
                source.close();
            }
        });
    }
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn notification(schema_version: u16, kind: ChangeKind) -> ChangeNotificationWire {
        ChangeNotificationWire {
            schema_version,
            kind,
            topic_id: Some(ideapot_kernel::Uuid::from_u128(7)),
            cursor: "token".to_owned(),
        }
    }

    #[test]
    fn unreadable_unknown_version_and_unknown_kind_reset_like_an_access_recheck() {
        assert_eq!(classify_notification(None), (None, true));
        let (parsed, reset) = classify_notification(Some(notification(2, ChangeKind::Material)));
        assert!(reset);
        let parsed = parsed.expect("an unknown version is kept as an unknown notification");
        assert_eq!(parsed.kind, ChangeKind::Unknown);
        assert_eq!(parsed.topic_id, None);
        for kind in [ChangeKind::Unknown, ChangeKind::AccessRecheck] {
            assert!(classify_notification(Some(notification(1, kind))).1);
        }
        for kind in [
            ChangeKind::Resync,
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Claim,
            ChangeKind::Share,
            ChangeKind::AiSession,
            ChangeKind::ExpertRequest,
            ChangeKind::Understanding,
            ChangeKind::Agreement,
            ChangeKind::Execution,
            ChangeKind::ParticipationScope,
            ChangeKind::ClientRelay,
        ] {
            let input = notification(1, kind);
            assert_eq!(
                classify_notification(Some(input.clone())),
                (Some(input), false)
            );
        }
    }

    type Seen = std::rc::Rc<std::cell::RefCell<Option<Minimum>>>;

    /// Notes the minimum a read of the topic follows. The component renders
    /// again whenever `rerender` changes, which replaces the memo's closure.
    #[component]
    fn MinimumNote() -> Element {
        let seen = use_context::<Seen>();
        let rerender = use_context::<Signal<u64>>();
        let _ = rerender();
        let minimum = use_minimum(
            Some(ideapot_kernel::Uuid::from_u128(7).to_string()),
            &[ChangeKind::Topic],
        );
        use_effect(move || *seen.borrow_mut() = Some(minimum()));
        rsx! {}
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_changes_the_minimum_without_a_notification() {
        let mut dom = VirtualDom::new(MinimumNote);
        let live = dom.in_scope(ScopeId::ROOT, || LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let seen = Seen::default();
        let rerender = dom.in_scope(ScopeId::ROOT, || Signal::new(0_u64));
        dom.provide_root_context(rerender);
        dom.provide_root_context(live);
        dom.provide_root_context(seen.clone());
        dom.rebuild_in_place();
        async fn settled(dom: &mut VirtualDom) {
            for _ in 0..4 {
                tokio::select! {
                    biased;
                    () = dom.wait_for_work() => {}
                    () = tokio::task::yield_now() => {}
                }
                dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
            }
        }
        let minimum = |cursor: Option<&str>, reset| {
            Some(Minimum {
                cursor: cursor.map(str::to_owned),
                reset,
            })
        };
        settled(&mut dom).await;
        assert_eq!(*seen.borrow(), minimum(None, 0));
        // A change of the topic: the cursor moves, no reset.
        dom.in_runtime(|| {
            let mut signal = live.notification;
            signal.set(Some(notification(1, ChangeKind::Topic)));
        });
        settled(&mut dom).await;
        assert_eq!(*seen.borrow(), minimum(Some("token"), 0));
        // A reset that came with no notification at all (a closed
        // connection) and one whose frame could not be read (no
        // notification either): the same cursor, a new generation each.
        for reset in 1..=2_u64 {
            // The component renders again between the cursor and the reset
            // (the memo's closure is replaced): the cursor is kept all the same.
            dom.in_runtime(|| {
                let mut rerender = rerender;
                rerender += 1;
            });
            settled(&mut dom).await;
            assert_eq!(*seen.borrow(), minimum(Some("token"), reset - 1));
            dom.in_runtime(|| {
                let (mut epoch, mut signal) = (live.epoch, live.notification);
                epoch += 1;
                if reset == 2 {
                    signal.set(None);
                }
            });
            settled(&mut dom).await;
            assert_eq!(*seen.borrow(), minimum(Some("token"), reset));
        }
    }

    #[test]
    fn pending_reads_retry_without_yielding_content_until_reflected() {
        let reads = Cell::new(0_u32);
        let pauses = Cell::new(0_u32);
        let future = retry_until_reflected(
            || {
                reads.set(reads.get() + 1);
                std::future::ready(Ok(if reads.get() < 3 {
                    ReflectedReadWire::Pending
                } else {
                    ReflectedReadWire::Ready {
                        value: "reflected",
                        cursor: "token".to_owned(),
                    }
                }))
            },
            || {
                pauses.set(pauses.get() + 1);
                std::future::ready(())
            },
        );
        let mut future = std::pin::pin!(future);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let std::task::Poll::Ready(result) = future.as_mut().poll(&mut context) else {
            panic!("ready reads and pauses complete in one poll");
        };
        assert_eq!(result.unwrap(), ("reflected", "token".to_owned()));
        assert_eq!((reads.get(), pauses.get()), (3, 2));
    }

    // ── One screen read's single flight ───────────────────────────────────

    /// A [`Flight`] driven as [`ReadFlight::read`] drives it: one read of the
    /// screen at a time (a newer reason replaces the read that waits, a
    /// request on the wire stays there until answered). `sent` holds the
    /// minimum of every request sent, `wire` the requests not answered and
    /// `most` the most that were ever on the wire at once.
    struct FlightDriver {
        flight: Flight,
        now: f64,
        pause: f64,
        spoken: bool,
        /// The screen's read: it waits to send (`false`) or its request is
        /// on the wire (`true`); none when it has its answer.
        read: Option<bool>,
        minimum: Option<String>,
        sent: Vec<Option<String>>,
        wire: usize,
        most: usize,
    }

    impl FlightDriver {
        fn new(pause: f64, spoken: bool) -> Self {
            Self {
                flight: Flight::default(),
                now: 0.0,
                pause,
                spoken,
                read: None,
                minimum: None,
                sent: Vec::new(),
                wire: 0,
                most: 0,
            }
        }

        /// A reason to read with `minimum`: a new read replaces the one there.
        fn ask(&mut self, minimum: Option<&str>) {
            self.minimum = minimum.map(str::to_owned);
            self.flight.asked(self.now);
            self.read = Some(false);
            self.poll();
        }

        /// What the next step of the waiting read is, as it asks now.
        fn step(&mut self) -> FlightStep {
            self.flight.step(self.now, self.pause, self.spoken)
        }

        fn poll(&mut self) {
            if self.read == Some(false) && self.step() == FlightStep::Send {
                self.flight.send();
                self.sent.push(self.minimum.clone());
                self.wire += 1;
                self.most = self.most.max(self.wire);
                self.read = Some(true);
            }
        }

        fn tick(&mut self, ms: f64) {
            self.now += ms;
            self.poll();
        }

        /// The live connection's first frame (or a reset) comes.
        fn speak(&mut self) {
            self.spoken = true;
        }

        /// The server answers the request on the wire.
        fn answer(&mut self) {
            assert_eq!(self.wire, 1, "a request is on the wire");
            self.wire -= 1;
            self.flight.settled();
            if self.read == Some(true) {
                self.read = None;
            }
            self.poll();
        }

        fn sent(&self) -> Vec<Option<&str>> {
            self.sent.iter().map(Option::as_deref).collect()
        }
    }

    #[test]
    fn a_change_during_a_flight_reads_once_after_it() {
        let mut read = FlightDriver::new(0.0, true);
        read.ask(Some("c0"));
        assert_eq!(read.sent(), [Some("c0")]);
        // Changes, a reset and Read again while it is on the wire: nothing
        // is sent.
        for cursor in ["c1", "c2", "c2", "c3"] {
            read.ask(Some(cursor));
            assert_eq!(read.sent(), [Some("c0")]);
        }
        // Its answer: exactly one more request, with the newest minimum,
        // and nothing after that one's answer.
        read.answer();
        assert_eq!(read.sent(), [Some("c0"), Some("c3")]);
        read.answer();
        assert_eq!(read.sent().len(), 2);
        assert_eq!(read.read, None);
        assert_eq!(read.most, 1);
    }

    #[test]
    fn one_flight_keeps_one_request_on_the_wire() {
        for seed in 1..=64_u64 {
            // A fixed pseudo-random sequence per seed (a linear congruential
            // generator), so every run tries the same sequences.
            let mut state = seed;
            let mut next = move || {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                state >> 33
            };
            let pause = [0.0, 300.0][usize::from(next() % 2 == 0)];
            let mut read = FlightDriver::new(pause, next() % 2 == 0);
            let (mut asked, mut latest) = (0_usize, None::<String>);
            for step in 0..200 {
                match next() % 5 {
                    0 | 1 => {
                        if next() % 2 == 0 {
                            latest = Some(format!("c{step}"));
                        }
                        asked += 1;
                        read.ask(latest.as_deref());
                    }
                    2 => read.tick(f64::from(u32::try_from(next() % 400).unwrap())),
                    3 if read.wire == 1 => read.answer(),
                    4 if !read.spoken => {
                        read.speak();
                        read.poll();
                    }
                    _ => {}
                }
                assert!(read.wire <= 1, "seed {seed}, step {step}");
            }
            // Time passes and every request is answered: the last request
            // carries the newest minimum (no reason is lost) and none was
            // sent without a reason.
            loop {
                if read.wire == 1 {
                    read.answer();
                } else if read.read == Some(false) {
                    read.tick(10_000.0);
                } else {
                    break;
                }
            }
            assert_eq!(read.most, usize::from(asked > 0), "seed {seed}");
            assert!(read.sent.len() <= asked, "seed {seed}");
            if asked > 0 {
                assert_eq!(read.sent.last(), Some(&latest), "seed {seed}");
            } else {
                assert!(read.sent.is_empty(), "seed {seed}");
            }
        }
    }

    #[test]
    fn a_burst_does_not_restart_the_pause() {
        let mut read = FlightDriver::new(300.0, true);
        read.ask(None);
        read.tick(300.0);
        read.answer();
        // A change, then every 200 ms another, each restarting the read: the
        // pause runs from the first one, so a request goes out 300 ms after
        // it, with the newest minimum.
        read.ask(Some("c1"));
        assert_eq!(read.step(), FlightStep::Until(600.0));
        read.tick(200.0);
        read.ask(Some("c2"));
        assert_eq!(read.step(), FlightStep::Until(600.0));
        assert_eq!(read.sent().len(), 1);
        read.tick(100.0);
        assert_eq!(read.sent(), [None, Some("c2")]);
        // The changes while it is on the wire are read after its answer,
        // 300 ms after the first of them at the earliest.
        read.tick(100.0);
        read.ask(Some("c3"));
        read.tick(200.0);
        read.ask(Some("c4"));
        assert_eq!(read.sent().len(), 2);
        read.answer();
        assert_eq!(read.sent().len(), 2);
        assert_eq!(read.step(), FlightStep::Until(1_000.0));
        read.tick(100.0);
        assert_eq!(read.sent(), [None, Some("c2"), Some("c4")]);
        assert_eq!(read.most, 1);
    }

    #[test]
    fn the_first_read_waits_for_the_first_frame_and_falls_back() {
        // Before the live connection speaks, the first read waits for it:
        // its first frame is the minimum of the one request.
        let mut read = FlightDriver::new(0.0, false);
        read.ask(None);
        assert_eq!(
            read.step(),
            FlightStep::Until(f64::from(FIRST_FRAME_WAIT_MS))
        );
        read.tick(500.0);
        assert!(read.sent.is_empty());
        read.speak();
        read.ask(Some("resync"));
        assert_eq!(read.sent(), [Some("resync")]);
        // No frame by the end of the wait (a read again meanwhile does not
        // start it over): one request without a minimum.
        let mut silent = FlightDriver::new(0.0, false);
        silent.ask(None);
        silent.tick(1_000.0);
        silent.ask(None);
        silent.tick(1_999.0);
        assert!(silent.sent.is_empty());
        silent.tick(1.0);
        assert_eq!(silent.sent(), [None::<&str>]);
        // Once a request was sent, later reads never wait for a frame.
        silent.answer();
        silent.ask(None);
        assert_eq!(silent.sent().len(), 2);
        // A page with no connection to wait for, or one that has spoken
        // already (another screen came first): at once.
        let mut spoken = FlightDriver::new(0.0, true);
        spoken.ask(None);
        assert_eq!(spoken.sent(), [None::<&str>]);
    }

    /// One answer of [`FlightHarness`]'s read.
    #[cfg(feature = "server")]
    type FlightAnswer = Result<(usize, String), ServerFnError>;

    /// What [`FlightHarness`] is handed and hands back.
    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct FlightProbe {
        name: &'static str,
        reason: Signal<u64>,
        read: Signal<Option<Resource<FlightAnswer>>>,
        flight: Signal<Option<ReadFlight>>,
    }

    /// A read under a flight that restarts with `reason` only (not with a
    /// reset).
    #[cfg(feature = "server")]
    #[component]
    fn FlightHarness() -> Element {
        let probe = use_context::<FlightProbe>();
        let flight = use_read_flight();
        let reader = flight.clone();
        let resource = use_resource(move || {
            let reason = (probe.reason)();
            let flight = reader.clone();
            async move {
                flight
                    .read(0, move || {
                        held_reads::read(probe.name, Some(format!("c{reason}")), |number| number)
                    })
                    .await
            }
        });
        use_hook(|| {
            let mut handed = probe.read;
            handed.set(Some(resource));
            let mut shared = probe.flight;
            shared.set(Some(flight.clone()));
        });
        rsx! {}
    }

    #[cfg(feature = "server")]
    fn flight_harness(name: &'static str) -> (VirtualDom, FlightProbe, LiveState) {
        let mut dom = VirtualDom::new(FlightHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || FlightProbe {
            name,
            reason: Signal::new(0),
            read: Signal::new(None),
            flight: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, held_reads::live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    #[cfg(feature = "server")]
    fn answer_cursor(dom: &VirtualDom, probe: FlightProbe) -> Option<Option<String>> {
        dom.in_runtime(|| {
            let read = probe.read.peek().expect("the harness hands over its read");
            let answer = read.read_unchecked();
            answer
                .as_ref()
                .map(|answer| answer.as_ref().map(|(_, cursor)| cursor.clone()).ok())
        })
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn an_answer_sent_before_a_reset_is_not_applied() {
        let (mut dom, probe, live) = flight_harness("flight");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("flight").len(), 1);
        // A reset while the request is on the wire sends nothing yet.
        held_reads::reset(&mut dom, live);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::on_the_wire("flight"), 1);
        // Its answer is from before the reset: the read does not take it and
        // sends one more request for the reset.
        held_reads::answer("flight");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("flight").len(), 2);
        assert_eq!(answer_cursor(&dom, probe), None);
        held_reads::answer("flight");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("flight").len(), 2);
        assert_eq!(answer_cursor(&dom, probe), Some(Some("r1".to_owned())));
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_superseded_pending_attempt_releases_the_slot_for_the_newest_minimum() {
        test_clock::install();
        let name = "obsolete pending";
        let (mut dom, probe, live) = flight_harness(name);
        held_reads::drive(&mut dom).await;
        held_reads::reset(&mut dom, live);
        for reason in 1..=3 {
            dom.in_runtime(|| {
                let mut current = probe.reason;
                current.set(reason);
            });
            held_reads::drive(&mut dom).await;
            assert_eq!(held_reads::sent(name), [Some("c0".to_owned())]);
            assert_eq!(held_reads::on_the_wire(name), 1);
        }

        held_reads::pending(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(
            held_reads::sent(name),
            [Some("c0".into()), Some("c3".into())]
        );
        assert_eq!(held_reads::on_the_wire(name), 1);
        assert_eq!(answer_cursor(&dom, probe), None);
        test_clock::advance(f64::from(PENDING_RETRY_MS));
        held_reads::drive(&mut dom).await;
        assert_eq!(
            held_reads::sent(name).len(),
            2,
            "the obsolete minimum never retries"
        );
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(answer_cursor(&dom, probe), Some(Some("r1".into())));
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_current_pending_attempt_retries_after_backoff() {
        test_clock::install();
        let name = "current pending";
        let (mut dom, probe, _) = flight_harness(name);
        held_reads::drive(&mut dom).await;
        held_reads::pending(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::on_the_wire(name), 0);
        assert_eq!(answer_cursor(&dom, probe), None);
        test_clock::advance(f64::from(PENDING_RETRY_MS - 1));
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name).len(), 1);
        test_clock::advance(1.0);
        held_reads::drive(&mut dom).await;
        assert_eq!(
            held_reads::sent(name),
            [Some("c0".into()), Some("c0".into())]
        );
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(answer_cursor(&dom, probe), Some(Some("r1".into())));
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn repeated_restarts_leave_only_the_current_waiter_registered() {
        let name = "repeated restarts";
        let (mut dom, probe, _) = flight_harness(name);
        held_reads::drive(&mut dom).await;
        let flight = dom.in_runtime(|| probe.flight.peek().clone().unwrap());
        for reason in 1..=64 {
            dom.in_runtime(|| {
                let mut current = probe.reason;
                current.set(reason);
            });
            held_reads::drive(&mut dom).await;
            assert_eq!(flight.state.borrow().waiting.len(), 1);
            assert_eq!(held_reads::on_the_wire(name), 1);
        }
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(flight.state.borrow().waiting.is_empty());
        assert_eq!(
            held_reads::sent(name),
            [Some("c0".into()), Some("c64".into())]
        );
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(answer_cursor(&dom, probe), Some(Some("r1".into())));
    }
}
