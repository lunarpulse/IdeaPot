// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-process admission of the fetches a member's request starts (OQ-5).
//!
//! `admit` judges the shared `connector` budget immediately and never waits:
//! a refusal is returned before any network call, so the answer time is
//! bounded and a test can drive the limits deterministically. A permit is an
//! RAII guard held for exactly the fetch (success, failure, time-out or a
//! dropped future) and never across a commit. Every permitted start counts
//! in the member's time window whatever the fetch's result; a refusal counts
//! nowhere. The keys are the member's principal id and the connection id,
//! kept in memory only: nothing here is logged, shown or stored.
//!
//! The limits are per server process. Several instances do not add up.

use std::collections::{BTreeMap, VecDeque};
use std::sync::LazyLock;

use parking_lot::Mutex;

use crate::input_budget::{input_budget, ConnectorBudget};
use crate::Uuid;

/// Members tracked before expired windows are swept.
const SWEEP_AT: usize = 1024;

/// Why a fetch was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionRefusal {
    /// The member already has a fetch running.
    MemberBusy,
    /// The member started too many fetches inside the window.
    MemberRate,
    /// The connection or the whole process is at its limit.
    Busy,
}

impl AdmissionRefusal {
    /// The fixed sentence the member sees.
    pub fn message(self) -> &'static str {
        match self {
            Self::MemberBusy => {
                "You already have an import in progress. Wait for it to finish, then try again."
            }
            Self::MemberRate => "You have started too many imports recently. Try again shortly.",
            Self::Busy => "Too many imports are running right now. Try again shortly.",
        }
    }
}

#[derive(Default)]
struct State {
    running: u32,
    per_connection: BTreeMap<String, u32>,
    per_member: BTreeMap<Uuid, u32>,
    /// Start times (microseconds) inside the window, oldest first.
    starts: BTreeMap<Uuid, VecDeque<i64>>,
}

pub struct ConnectorAdmission {
    limits: ConnectorBudget,
    state: Mutex<State>,
}

/// A running fetch's claim on the limits; dropping it releases them.
#[must_use = "the permit is the claim on the limits for the fetch"]
pub struct AdmissionPermit<'a> {
    admission: &'a ConnectorAdmission,
    member: Uuid,
    connection: String,
}

impl Drop for AdmissionPermit<'_> {
    fn drop(&mut self) {
        let mut state = self.admission.state.lock();
        state.running = state.running.saturating_sub(1);
        release(&mut state.per_connection, &self.connection);
        release(&mut state.per_member, &self.member);
    }
}

fn release<K: Ord + Clone>(counts: &mut BTreeMap<K, u32>, key: &K) {
    if let Some(count) = counts.get_mut(key) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            counts.remove(key);
        }
    }
}

impl ConnectorAdmission {
    pub fn new(limits: &ConnectorBudget) -> Self {
        Self {
            limits: limits.clone(),
            state: Mutex::new(State::default()),
        }
    }

    /// Starts a fetch for `member` on `connection` at `now_micros`, or
    /// refuses at once. Order: the member's own limits first, then the
    /// connection's, then the process's, so a member sees their own cause.
    pub fn admit(
        &self,
        member: Uuid,
        connection: &str,
        now_micros: i64,
    ) -> Result<AdmissionPermit<'_>, AdmissionRefusal> {
        let window = i64::try_from(self.limits.member_window_ms)
            .unwrap_or(i64::MAX)
            .saturating_mul(1000);
        let mut guard = self.state.lock();
        let State {
            running,
            per_connection,
            per_member,
            starts,
        } = &mut *guard;
        if per_member.get(&member).copied().unwrap_or(0) >= self.limits.max_concurrent_per_member {
            return Err(AdmissionRefusal::MemberBusy);
        }
        if starts.len() >= SWEEP_AT {
            // A clock that went back can leave an expired start behind a live
            // one, so every start is judged on its own.
            starts.retain(|_, recent| {
                recent.retain(|start| expires(*start, window) > now_micros);
                !recent.is_empty()
            });
        }
        let recent = starts.entry(member).or_default();
        recent.retain(|start| expires(*start, window) > now_micros);
        if recent.len() >= self.limits.member_fetches_per_window as usize {
            return Err(AdmissionRefusal::MemberRate);
        }
        if per_connection.get(connection).copied().unwrap_or(0)
            >= self.limits.max_concurrent_per_connection
            || *running >= self.limits.max_concurrent
        {
            return Err(AdmissionRefusal::Busy);
        }
        // Granted: only now does the start count.
        recent.push_back(now_micros);
        *running += 1;
        *per_connection.entry(connection.to_owned()).or_default() += 1;
        *per_member.entry(member).or_default() += 1;
        Ok(AdmissionPermit {
            admission: self,
            member,
            connection: connection.to_owned(),
        })
    }
}

/// When a start stops counting: the end of its window.
fn expires(start: i64, window: i64) -> i64 {
    start.saturating_add(window)
}

static ADMISSION: LazyLock<ConnectorAdmission> =
    LazyLock::new(|| ConnectorAdmission::new(&input_budget().connector));

/// The process-wide admission over the committed `connector` budget.
pub fn connector_admission() -> &'static ConnectorAdmission {
    &ADMISSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;

    const SECOND: i64 = 1_000_000;

    fn limits(total: u32, connection: u32, member: u32, per_window: u32) -> ConnectorBudget {
        ConnectorBudget {
            max_concurrent: total,
            max_concurrent_per_connection: connection,
            max_concurrent_per_member: member,
            member_fetches_per_window: per_window,
            member_window_ms: 10_000,
        }
    }

    fn who(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn a_member_with_a_fetch_running_is_refused_until_it_ends() {
        let admission = ConnectorAdmission::new(&limits(4, 4, 1, 100));
        let first = admission.admit(who(1), "docs", 0).unwrap();
        assert_eq!(
            admission.admit(who(1), "docs", 0).err(),
            Some(AdmissionRefusal::MemberBusy)
        );
        // Another member is unaffected.
        let other = admission.admit(who(2), "docs", 0).unwrap();
        drop(first);
        let again = admission.admit(who(1), "docs", 0).unwrap();
        drop((other, again));
    }

    #[test]
    fn the_per_member_limit_is_exact_at_the_boundary() {
        let admission = ConnectorAdmission::new(&limits(8, 8, 2, 100));
        let a = admission.admit(who(1), "docs", 0).unwrap();
        let b = admission.admit(who(1), "docs", 0).unwrap();
        assert_eq!(
            admission.admit(who(1), "docs", 0).err(),
            Some(AdmissionRefusal::MemberBusy)
        );
        drop(a);
        let c = admission.admit(who(1), "docs", 0).unwrap();
        drop((b, c));
    }

    #[test]
    fn the_window_counts_granted_starts_and_expires_on_the_clock() {
        let admission = ConnectorAdmission::new(&limits(4, 4, 4, 3));
        // Starts finish at once (the permit drops), but still count.
        for offset in 0..3 {
            drop(admission.admit(who(1), "docs", offset * SECOND).unwrap());
        }
        assert_eq!(
            admission.admit(who(1), "docs", 3 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
        // One second before the oldest start leaves the 10 s window: refused.
        assert_eq!(
            admission.admit(who(1), "docs", 9 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
        // The start at 0 expires at exactly 10 s: one slot opens, not two.
        drop(admission.admit(who(1), "docs", 10 * SECOND).unwrap());
        assert_eq!(
            admission.admit(who(1), "docs", 10 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
        // Everything has expired a window after the last start.
        drop(admission.admit(who(1), "docs", 21 * SECOND).unwrap());
        // Another member has their own window.
        drop(admission.admit(who(2), "docs", 3 * SECOND).unwrap());
    }

    #[test]
    fn a_refusal_does_not_count_in_the_window() {
        let admission = ConnectorAdmission::new(&limits(1, 1, 1, 2));
        let held = admission.admit(who(1), "docs", 0).unwrap();
        // Busy for the member (concurrent), refused: not counted.
        for _ in 0..5 {
            assert_eq!(
                admission.admit(who(1), "docs", SECOND).err(),
                Some(AdmissionRefusal::MemberBusy)
            );
        }
        // The process is full for another member: refused: not counted either.
        for _ in 0..5 {
            assert_eq!(
                admission.admit(who(2), "other", SECOND).err(),
                Some(AdmissionRefusal::Busy)
            );
        }
        drop(held);
        // Member 1 started once, so one more start is still allowed.
        drop(admission.admit(who(1), "docs", 2 * SECOND).unwrap());
        assert_eq!(
            admission.admit(who(1), "docs", 3 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
        // Member 2 was never counted.
        drop(admission.admit(who(2), "other", 3 * SECOND).unwrap());
        drop(admission.admit(who(2), "other", 3 * SECOND).unwrap());
    }

    #[test]
    fn the_connection_and_process_limits_refuse_as_busy() {
        let admission = ConnectorAdmission::new(&limits(3, 2, 3, 100));
        let a = admission.admit(who(1), "docs", 0).unwrap();
        let b = admission.admit(who(2), "docs", 0).unwrap();
        // The connection is full for a third member.
        assert_eq!(
            admission.admit(who(3), "docs", 0).err(),
            Some(AdmissionRefusal::Busy)
        );
        // Another connection still has room, until the process is full.
        let c = admission.admit(who(3), "wiki", 0).unwrap();
        assert_eq!(
            admission.admit(who(4), "other", 0).err(),
            Some(AdmissionRefusal::Busy)
        );
        drop(a);
        let d = admission.admit(who(4), "other", 0).unwrap();
        drop((b, c, d));
        // All released: the counters are empty again.
        let state = admission.state.lock();
        assert_eq!(state.running, 0);
        assert!(state.per_connection.is_empty());
        assert!(state.per_member.is_empty());
    }

    #[test]
    fn a_dropped_permit_releases_even_when_the_fetch_future_is_dropped() {
        let admission = ConnectorAdmission::new(&limits(1, 1, 1, 100));
        {
            let fetch = async {
                let _permit = admission.admit(who(1), "docs", 0).unwrap();
                std::future::pending::<()>().await;
            };
            // Poll once so the permit is taken, then drop the future.
            let waker = std::task::Waker::noop();
            let mut context = std::task::Context::from_waker(waker);
            let mut fetch = Box::pin(fetch);
            assert!(fetch.as_mut().poll(&mut context).is_pending());
            assert_eq!(
                admission.admit(who(2), "docs", 0).err(),
                Some(AdmissionRefusal::Busy)
            );
        }
        drop(admission.admit(who(2), "docs", 0).unwrap());
    }

    #[test]
    fn expired_windows_are_swept_without_losing_live_ones() {
        let admission = ConnectorAdmission::new(&limits(4, 4, 4, 1));
        for member in 0..SWEEP_AT as u128 {
            drop(admission.admit(who(member), "docs", 0).unwrap());
        }
        // A live start (member 5000) must survive the sweep triggered here.
        drop(admission.admit(who(5000), "docs", 100 * SECOND).unwrap());
        assert_eq!(
            admission.admit(who(5000), "docs", 101 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
        assert!(admission.state.lock().starts.len() < SWEEP_AT);
    }

    #[test]
    fn a_clock_that_went_back_does_not_keep_an_expired_start_alive() {
        let admission = ConnectorAdmission::new(&limits(4, 4, 4, 2));
        // A start stamped at 50 s, then one at 0 s (the clock regressed).
        drop(admission.admit(who(1), "docs", 50 * SECOND).unwrap());
        drop(admission.admit(who(1), "docs", 0).unwrap());
        // At 11 s the 0 s start has expired (10 s window); the 50 s one has
        // not. Only one start counts, so one more is allowed.
        drop(admission.admit(who(1), "docs", 11 * SECOND).unwrap());
        assert_eq!(
            admission.admit(who(1), "docs", 12 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
    }

    #[test]
    fn the_sweep_keeps_a_live_start_behind_an_expired_one() {
        let admission = ConnectorAdmission::new(&limits(4, 4, 4, 2));
        drop(admission.admit(who(7), "docs", 100 * SECOND).unwrap());
        drop(admission.admit(who(7), "docs", 0).unwrap());
        for member in 0..SWEEP_AT as u128 {
            drop(admission.admit(who(1000 + member), "docs", 0).unwrap());
        }
        // The sweep runs here; member 7's 100 s start is live at 50 s.
        drop(admission.admit(who(7), "docs", 50 * SECOND).unwrap());
        assert_eq!(
            admission.admit(who(7), "docs", 51 * SECOND).err(),
            Some(AdmissionRefusal::MemberRate)
        );
    }

    #[test]
    fn the_refusal_sentences_are_fixed() {
        assert_eq!(
            AdmissionRefusal::MemberBusy.message(),
            "You already have an import in progress. Wait for it to finish, then try again."
        );
        assert_eq!(
            AdmissionRefusal::MemberRate.message(),
            "You have started too many imports recently. Try again shortly."
        );
        assert_eq!(
            AdmissionRefusal::Busy.message(),
            "Too many imports are running right now. Try again shortly."
        );
    }

    #[test]
    fn the_process_admission_uses_the_committed_budget() {
        assert_eq!(connector_admission().limits, input_budget().connector);
    }
}
