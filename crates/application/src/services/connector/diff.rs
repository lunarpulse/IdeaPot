// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The registrant's difference view between the version of an online document
//! in use and the newer version found at its source.
//!
//! Both texts are read from the content store (each verified against the
//! digest the ledger recorded), so nothing is fetched and nothing is written:
//! the result is a derived read. Authorization comes before any content read.
//! The lines are the pieces of `text.split('\n')`, so a text that gains or
//! loses its final line feed differs by its last, empty line. A common head and
//! tail are set aside, a hand-written Myers shortest edit script covers the
//! middle, and the work is bounded: a text with more than `max_lines` lines or a
//! middle whose edit script needs more than `max_changed_lines` removed and
//! added lines yields no rows, only the closed reason.
use super::{authorize, material_unavailable, ConnectorPorts, SERVICE};
use crate::input_budget::{input_budget, VersionDiffBudget};
use crate::services::observe;
use crate::services::topic_command::person;
use crate::services::workbench::{allowed_materials, domain_error, Fold, WorkbenchError};
use crate::{AccessReadPort, AccessService, ContentDigest, ContentRef, Principal};
use ideapot_domain::source;
use ideapot_wire::connector::{
    DiffComparisonWire, DiffRowWire, DiffSideWire, GitCommitWire, OnlineVersionDiffRequestWire,
    OnlineVersionDiffWire, ONLINE_COMPARE_NOT_HUMAN, ONLINE_COMPARE_NOT_REGISTRANT,
    ONLINE_COMPARE_NO_NEWER,
};
use std::collections::BTreeMap;

const COMPARE: &str = "CompareOnlineVersions";

/// One line of the answer; the texts are borrowed from the compared texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DiffRow<'a> {
    Same {
        left: u32,
        right: u32,
        text: &'a str,
    },
    Changed {
        left: u32,
        left_text: &'a str,
        right: u32,
        right_text: &'a str,
    },
    Removed {
        left: u32,
        text: &'a str,
    },
    Added {
        right: u32,
        text: &'a str,
    },
    Skipped {
        count: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffSummary<'a> {
    /// Rows that stand alone; a removed line paired with an added one is one
    /// `changed`.
    pub(crate) added: u32,
    pub(crate) removed: u32,
    pub(crate) changed: u32,
    pub(crate) rows: Vec<DiffRow<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DiffOutcome<'a> {
    Lines(DiffSummary<'a>),
    TooLong,
    TooDifferent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Same,
    Remove,
    Add,
}

/// The lines of `text`, or `None` when there are more than `max_lines`: the
/// split stops one past the limit, so an oversized text costs no more than
/// the limit to refuse.
fn bounded_lines(text: &str, max_lines: usize) -> Option<Vec<&str>> {
    let lines: Vec<&str> = text.split('\n').take(max_lines.saturating_add(1)).collect();
    (lines.len() <= max_lines).then_some(lines)
}

/// Line difference of two texts within `budget`.
pub(crate) fn line_diff<'a>(
    reviewed: &'a str,
    latest: &'a str,
    budget: &VersionDiffBudget,
) -> DiffOutcome<'a> {
    let max_lines = budget.max_lines as usize;
    let (Some(left), Some(right)) = (
        bounded_lines(reviewed, max_lines),
        bounded_lines(latest, max_lines),
    ) else {
        return DiffOutcome::TooLong;
    };
    let head = left
        .iter()
        .zip(&right)
        .take_while(|(old, new)| old == new)
        .count();
    let tail = left[head..]
        .iter()
        .rev()
        .zip(right[head..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    let middle_left = &left[head..left.len() - tail];
    let middle_right = &right[head..right.len() - tail];
    // Equal lines get equal numbers, so the search compares integers whatever
    // the lines' length.
    let mut numbers: BTreeMap<&str, u32> = BTreeMap::new();
    let mut number = |line: &'a str| {
        let next = numbers.len() as u32;
        *numbers.entry(line).or_insert(next)
    };
    let old: Vec<u32> = middle_left.iter().map(|&line| number(line)).collect();
    let new: Vec<u32> = middle_right.iter().map(|&line| number(line)).collect();
    let Some(script) = shortest_script(&old, &new, budget.max_changed_lines as usize) else {
        return DiffOutcome::TooDifferent;
    };
    let mut ops = Vec::with_capacity(head + script.len() + tail);
    ops.extend(std::iter::repeat_n(Op::Same, head));
    ops.extend(script);
    ops.extend(std::iter::repeat_n(Op::Same, tail));
    DiffOutcome::Lines(assemble(&ops, &left, &right, budget.context_lines as usize))
}

/// The shortest edit script from `old` to `new`, or `None` when it removes and
/// adds more than `limit` lines. Memory is quadratic in the script's length.
fn shortest_script(old: &[u32], new: &[u32], limit: usize) -> Option<Vec<Op>> {
    let (n, m) = (old.len() as isize, new.len() as isize);
    let reach = (n + m).min(limit as isize);
    // `v[k + reach + 1]` is the furthest x on diagonal k.
    let at = |k: isize| (k + reach + 1) as usize;
    let mut v = vec![0_isize; (2 * reach + 3) as usize];
    // The frontier at the start of each round, only the diagonals it can read.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=reach {
        trace.push(v[at(-d - 1)..=at(d + 1)].to_vec());
        let mut k = -d;
        while k <= d {
            let down = k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]);
            let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            let mut y = x - k;
            while x < n && y < m && old[x as usize] == new[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, n, m));
            }
            k += 2;
        }
    }
    None
}

fn backtrack(trace: &[Vec<isize>], n: isize, m: isize) -> Vec<Op> {
    let (mut x, mut y) = (n, m);
    let mut ops = Vec::new();
    for (d, frontier) in trace.iter().enumerate().rev() {
        let d = d as isize;
        let at = |k: isize| (k + d + 1) as usize;
        let k = x - y;
        let down = k == -d || (k != d && frontier[at(k - 1)] < frontier[at(k + 1)]);
        let previous_k = if down { k + 1 } else { k - 1 };
        let previous_x = frontier[at(previous_k)];
        let previous_y = previous_x - previous_k;
        while x > previous_x && y > previous_y {
            ops.push(Op::Same);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if down { Op::Add } else { Op::Remove });
        }
        x = previous_x;
        y = previous_y;
    }
    ops.reverse();
    ops
}

/// Pairs each run of changes, numbers the lines and folds long unchanged
/// stretches to `context` lines next to a change.
fn assemble<'a>(
    ops: &[Op],
    left: &[&'a str],
    right: &[&'a str],
    context: usize,
) -> DiffSummary<'a> {
    let mut summary = DiffSummary {
        added: 0,
        removed: 0,
        changed: 0,
        rows: Vec::new(),
    };
    let (mut at_left, mut at_right) = (0_usize, 0_usize);
    let mut at = 0;
    // The unchanged lines since the last change, as (left, right) indexes.
    let mut quiet: Vec<(usize, usize)> = Vec::new();
    let mut changed_any = false;
    while at < ops.len() {
        if ops[at] == Op::Same {
            quiet.push((at_left, at_right));
            at_left += 1;
            at_right += 1;
            at += 1;
            continue;
        }
        fold(
            &mut summary.rows,
            &quiet,
            left,
            !changed_any,
            false,
            context,
        );
        quiet.clear();
        changed_any = true;
        let (mut removed, mut added) = (Vec::new(), Vec::new());
        while at < ops.len() && ops[at] != Op::Same {
            if ops[at] == Op::Remove {
                removed.push(at_left);
                at_left += 1;
            } else {
                added.push(at_right);
                at_right += 1;
            }
            at += 1;
        }
        let paired = removed.len().min(added.len());
        for (&old, &new) in removed.iter().zip(&added) {
            summary.rows.push(DiffRow::Changed {
                left: line_number(old),
                left_text: left[old],
                right: line_number(new),
                right_text: right[new],
            });
        }
        for &old in &removed[paired..] {
            summary.rows.push(DiffRow::Removed {
                left: line_number(old),
                text: left[old],
            });
        }
        for &new in &added[paired..] {
            summary.rows.push(DiffRow::Added {
                right: line_number(new),
                text: right[new],
            });
        }
        summary.changed += paired as u32;
        summary.removed += (removed.len() - paired) as u32;
        summary.added += (added.len() - paired) as u32;
    }
    if changed_any {
        fold(&mut summary.rows, &quiet, left, false, true, context);
    } else {
        summary.rows.push(DiffRow::Skipped {
            count: quiet.len() as u32,
        });
    }
    summary
}

/// 1-based line number of the 0-based `index`.
fn line_number(index: usize) -> u32 {
    index as u32 + 1
}

/// Pushes an unchanged stretch. A stretch longer than the context it needs
/// (both sides between two changes, one side at either end) keeps only the
/// lines next to its changes and says how many it left out.
fn fold<'a>(
    rows: &mut Vec<DiffRow<'a>>,
    quiet: &[(usize, usize)],
    left: &[&'a str],
    first: bool,
    last: bool,
    context: usize,
) {
    let before = if first { 0 } else { context };
    let after = if last { 0 } else { context };
    let keep = |rows: &mut Vec<DiffRow<'a>>, lines: &[(usize, usize)]| {
        for &(old, new) in lines {
            rows.push(DiffRow::Same {
                left: line_number(old),
                right: line_number(new),
                text: left[old],
            });
        }
    };
    // Lines kept after the previous change are `before`, those kept before the
    // next change are `after`.
    if quiet.len() > before + after {
        keep(rows, &quiet[..before]);
        rows.push(DiffRow::Skipped {
            count: (quiet.len() - before - after) as u32,
        });
        keep(rows, &quiet[quiet.len() - after..]);
    } else {
        keep(rows, quiet);
    }
}

/// The wire form of a computed difference.
fn comparison(outcome: DiffOutcome<'_>, budget: &VersionDiffBudget) -> DiffComparisonWire {
    match outcome {
        DiffOutcome::TooLong => DiffComparisonWire::TooLong {
            max_lines: budget.max_lines,
        },
        DiffOutcome::TooDifferent => DiffComparisonWire::TooDifferent {
            max_changed_lines: budget.max_changed_lines,
        },
        DiffOutcome::Lines(summary) => DiffComparisonWire::Lines {
            added: summary.added,
            removed: summary.removed,
            changed: summary.changed,
            rows: summary
                .rows
                .into_iter()
                .map(|row| match row {
                    DiffRow::Same { left, right, text } => DiffRowWire::Same {
                        left,
                        right,
                        text: text.to_owned(),
                    },
                    DiffRow::Changed {
                        left,
                        left_text,
                        right,
                        right_text,
                    } => DiffRowWire::Changed {
                        left,
                        left_text: left_text.to_owned(),
                        right,
                        right_text: right_text.to_owned(),
                    },
                    DiffRow::Removed { left, text } => DiffRowWire::Removed {
                        left,
                        text: text.to_owned(),
                    },
                    DiffRow::Added { right, text } => DiffRowWire::Added {
                        right,
                        text: text.to_owned(),
                    },
                    DiffRow::Skipped { count } => DiffRowWire::Skipped { count },
                })
                .collect(),
        },
    }
}

/// The stored text behind `reference`, only when it is the text the ledger
/// recorded the digest of; anything else is unavailable, never an empty or a
/// different document.
async fn stored(
    ports: &ConnectorPorts<'_>,
    reference: &ContentRef,
    digest: Option<ContentDigest>,
) -> Result<(String, ContentDigest), WorkbenchError> {
    let digest = digest.ok_or(WorkbenchError::Unavailable)?;
    let text = ports
        .content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    if ContentDigest::of(text.as_bytes()) != digest {
        return Err(WorkbenchError::Unavailable);
    }
    Ok((text, digest))
}

fn side(
    version: Option<u64>,
    text: &str,
    digest: ContentDigest,
    connector: &crate::ConnectorSource,
) -> DiffSideWire {
    DiffSideWire {
        version,
        sha256: digest.to_string(),
        lines: text.split('\n').count() as u32,
        commit: connector
            .git
            .as_ref()
            .and_then(|git| git.pin.as_ref())
            .map(|pin| GitCommitWire {
                sha: pin.commit.as_str().to_owned(),
                committed_at_micros: pin.committed_at_micros,
            }),
    }
}

/// What differs between the version in use and the newer version the registrant
/// was told of. Reads one snapshot and the two stored texts, and writes and
/// fetches nothing.
pub async fn compare_online_versions(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineVersionDiffRequestWire,
) -> Result<OnlineVersionDiffWire, WorkbenchError> {
    observe::command(
        SERVICE,
        COMPARE,
        request.topic_id,
        compare_inner(ports, principal, request, input_budget().version_diff),
    )
    .await
}

async fn compare_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineVersionDiffRequestWire,
    budget: VersionDiffBudget,
) -> Result<(OnlineVersionDiffWire, bool), WorkbenchError> {
    let principal_id = person(principal, ONLINE_COMPARE_NOT_HUMAN)?;
    let topic_id = request.topic_id;
    let snapshot = ports
        .reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    let fold = Fold::from_snapshot(&snapshot);
    let material = fold
        .materials
        .get(&request.material_id)
        .filter(|_| {
            allowed_materials(principal_id, &snapshot, &fold).contains(&request.material_id)
        })
        .ok_or_else(material_unavailable)?;
    if material.registration.registered_by != principal_id {
        return Err(WorkbenchError::Invalid(
            ONLINE_COMPARE_NOT_REGISTRANT.into(),
        ));
    }
    if material.malformed() {
        return Err(WorkbenchError::Unavailable);
    }
    if material.withdrawal.is_some() {
        return Err(domain_error(source::SourceError::Withdrawn));
    }
    // A requested deletion stops the comparison before either stored text is
    // read.
    if material.text_blocked() {
        return Err(material_unavailable());
    }
    let no_newer = || WorkbenchError::Invalid(ONLINE_COMPARE_NO_NEWER.into());
    let pending = material.pending_upstream.as_ref().ok_or_else(no_newer)?;
    let current = material.current_connector().ok_or_else(no_newer)?;
    let in_use = material
        .at_version(material.version)
        .ok_or(WorkbenchError::Unavailable)?;
    let (reviewed_text, reviewed_digest) = stored(ports, &in_use.body, current.body_sha256).await?;
    let (latest_text, latest_digest) =
        stored(ports, &pending.body, pending.connector.body_sha256).await?;
    // A member removed while the texts were read gets nothing.
    authorize(ports, principal_id, topic_id).await?;
    let answer = OnlineVersionDiffWire {
        reviewed: side(
            Some(material.version),
            &reviewed_text,
            reviewed_digest,
            current,
        ),
        latest: side(None, &latest_text, latest_digest, &pending.connector),
        comparison: comparison(line_diff(&reviewed_text, &latest_text, &budget), &budget),
    };
    Ok((answer, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(max_lines: u32, max_changed_lines: u32, context_lines: u32) -> VersionDiffBudget {
        VersionDiffBudget {
            max_lines,
            max_changed_lines,
            context_lines,
        }
    }

    fn lines<'a>(outcome: DiffOutcome<'a>) -> DiffSummary<'a> {
        match outcome {
            DiffOutcome::Lines(summary) => summary,
            other => panic!("{other:?}"),
        }
    }

    fn same(left: u32, right: u32, text: &str) -> DiffRow<'_> {
        DiffRow::Same { left, right, text }
    }

    #[test]
    fn identical_texts_have_nothing_to_show_but_how_many_lines_were_left_out() {
        let summary = lines(line_diff("a\nb\n", "a\nb\n", &budget(10, 10, 3)));
        assert_eq!((summary.added, summary.removed, summary.changed), (0, 0, 0));
        assert_eq!(summary.rows, vec![DiffRow::Skipped { count: 3 }]);
    }

    #[test]
    fn a_change_in_the_middle_keeps_the_context_and_pairs_removed_with_added() {
        let summary = lines(line_diff(
            "a\nb\nc\nd\ne",
            "a\nb\nX\nd\ne",
            &budget(10, 10, 1),
        ));
        assert_eq!(
            summary.rows,
            vec![
                DiffRow::Skipped { count: 1 },
                same(2, 2, "b"),
                DiffRow::Changed {
                    left: 3,
                    left_text: "c",
                    right: 3,
                    right_text: "X"
                },
                same(4, 4, "d"),
                DiffRow::Skipped { count: 1 },
            ]
        );
        assert_eq!((summary.added, summary.removed, summary.changed), (0, 0, 1));
    }

    #[test]
    fn added_and_removed_lines_stand_alone_after_the_pairs() {
        let summary = lines(line_diff("a\nb\nc", "a\nB\nB2\nB3\nc", &budget(10, 10, 3)));
        assert_eq!(
            summary.rows,
            vec![
                same(1, 1, "a"),
                DiffRow::Changed {
                    left: 2,
                    left_text: "b",
                    right: 2,
                    right_text: "B"
                },
                DiffRow::Added {
                    right: 3,
                    text: "B2"
                },
                DiffRow::Added {
                    right: 4,
                    text: "B3"
                },
                same(3, 5, "c"),
            ]
        );
        assert_eq!((summary.added, summary.removed, summary.changed), (2, 0, 1));
        let removal = lines(line_diff("a\nb\nc\nd", "a\nd", &budget(10, 10, 3)));
        assert_eq!(
            removal.rows,
            vec![
                same(1, 1, "a"),
                DiffRow::Removed { left: 2, text: "b" },
                DiffRow::Removed { left: 3, text: "c" },
                same(4, 2, "d"),
            ]
        );
        assert_eq!((removal.added, removal.removed, removal.changed), (0, 2, 0));
    }

    #[test]
    fn a_moved_block_is_a_removal_and_an_addition() {
        let summary = lines(line_diff(
            "a\nb\nc\nd\ne",
            "a\nd\ne\nb\nc",
            &budget(10, 10, 0),
        ));
        assert_eq!(summary.changed + summary.added + summary.removed, 4);
        assert_eq!(summary.added, 2);
        assert_eq!(summary.removed, 2);
    }

    #[test]
    fn only_the_last_line_feed_differs() {
        let gained = lines(line_diff("a", "a\n", &budget(10, 10, 3)));
        assert_eq!(
            gained.rows,
            vec![same(1, 1, "a"), DiffRow::Added { right: 2, text: "" }]
        );
        let lost = lines(line_diff("a\n", "a", &budget(10, 10, 3)));
        assert_eq!(
            lost.rows,
            vec![same(1, 1, "a"), DiffRow::Removed { left: 2, text: "" }]
        );
    }

    #[test]
    fn an_empty_text_against_one_line_changes_its_only_line() {
        let summary = lines(line_diff("", "one", &budget(10, 10, 3)));
        assert_eq!(
            summary.rows,
            vec![DiffRow::Changed {
                left: 1,
                left_text: "",
                right: 1,
                right_text: "one"
            }]
        );
    }

    #[test]
    fn the_fold_boundary_is_exactly_twice_the_context() {
        let make = |gap: usize| {
            let filler: Vec<String> = (0..gap).map(|n| format!("k{n}")).collect();
            let body = filler.join("\n");
            (format!("A\n{body}\nB"), format!("a\n{body}\nb"))
        };
        for (gap, folded) in [(5, false), (6, false), (7, true)] {
            let (old, new) = make(gap);
            let summary = lines(line_diff(&old, &new, &budget(100, 10, 3)));
            let skipped: Vec<_> = summary
                .rows
                .iter()
                .filter(|row| matches!(row, DiffRow::Skipped { .. }))
                .collect();
            assert_eq!(!skipped.is_empty(), folded, "gap {gap}: {:?}", summary.rows);
            if folded {
                assert_eq!(skipped, [&DiffRow::Skipped { count: 1 }]);
            }
        }
    }

    #[test]
    fn the_line_budget_allows_exactly_its_limit() {
        let text = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        let (old, new) = (text(5), text(5));
        let ok = line_diff(&old, &new, &budget(5, 5, 1));
        assert!(matches!(ok, DiffOutcome::Lines(_)));
        assert_eq!(
            line_diff(&text(6), &text(5), &budget(5, 5, 1)),
            DiffOutcome::TooLong
        );
        assert_eq!(
            line_diff(&text(5), &text(6), &budget(5, 5, 1)),
            DiffOutcome::TooLong
        );
    }

    #[test]
    fn a_newline_heavy_text_is_judged_by_its_line_count_at_the_limit() {
        // Only line breaks: n lines are n - 1 of them.
        let breaks = |lines: usize| "\n".repeat(lines - 1);
        let tight = budget(5, 5, 1);
        assert!(matches!(
            line_diff(&breaks(5), &breaks(5), &tight),
            DiffOutcome::Lines(_)
        ));
        for (old, new) in [(6, 5), (5, 6), (6, 6), (2_000_000, 1)] {
            assert_eq!(
                line_diff(&breaks(old), &breaks(new), &tight),
                DiffOutcome::TooLong,
                "{old} against {new}"
            );
        }
    }

    #[test]
    fn the_changed_line_budget_allows_exactly_its_limit() {
        let (old, new) = ("a\nb\nc", "x\ny\nz");
        // Three replaced lines are three removals and three additions.
        assert!(matches!(
            line_diff(old, new, &budget(10, 6, 1)),
            DiffOutcome::Lines(_)
        ));
        assert_eq!(
            line_diff(old, new, &budget(10, 5, 1)),
            DiffOutcome::TooDifferent
        );
    }

    #[test]
    fn markup_tabs_and_bidi_controls_pass_through_unchanged() {
        let odd = "\t<script>alert(1)</script> \u{202E}evil\u{2066}\u{200F} &amp;";
        let latest = format!("a\n{odd}");
        let summary = lines(line_diff("a", &latest, &budget(10, 10, 3)));
        assert_eq!(
            summary.rows,
            vec![
                same(1, 1, "a"),
                DiffRow::Added {
                    right: 2,
                    text: odd
                }
            ]
        );
    }

    #[test]
    fn a_huge_single_line_is_one_changed_row() {
        let old = "a".repeat(200_000);
        let new = format!("{old}b");
        let summary = lines(line_diff(&old, &new, &budget(5, 5, 3)));
        assert_eq!(summary.changed, 1);
        assert_eq!(summary.rows.len(), 1);
    }

    #[test]
    fn the_script_is_the_shortest_and_replays_to_the_new_text() {
        let old: Vec<String> = "a b c a b b a".split(' ').map(str::to_owned).collect();
        let new: Vec<String> = "c b a b a c".split(' ').map(str::to_owned).collect();
        let (old_text, new_text) = (old.join("\n"), new.join("\n"));
        let summary = lines(line_diff(&old_text, &new_text, &budget(100, 100, 100)));
        // The classic example's edit distance is 5.
        let removed = summary.removed + summary.changed;
        let added = summary.added + summary.changed;
        assert_eq!(removed + added, 5);
        let mut rebuilt = Vec::new();
        for row in &summary.rows {
            match row {
                DiffRow::Same { text, .. } | DiffRow::Added { text, .. } => rebuilt.push(*text),
                DiffRow::Changed { right_text, .. } => rebuilt.push(*right_text),
                _ => {}
            }
        }
        assert_eq!(rebuilt, new.iter().map(String::as_str).collect::<Vec<_>>());
        // The same input always gives the same rows.
        assert_eq!(
            summary,
            lines(line_diff(&old_text, &new_text, &budget(100, 100, 100)))
        );
    }
}
