// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 Git documents: the allowed sources, the no-write preview and the
//! register command, which is the Git branch of the registration form. The
//! draft, the preview and the retained registration request belong to the
//! page's online commands ([`crate::online_material::OnlineMaterial`]), not to
//! the form, so the form closing, a live refresh or a reload cannot drop them
//! and the recovery of a lost answer is offered outside the form.
use crate::command::{failure, Command, Failure};
use crate::controls::{
    ActionControl, ActionKind, FeedbackMessage, InputControl, SelectControl, Tone,
};
use crate::form::{Issue, Issues};
use crate::i18n::{use_text, Msg};
use crate::online_material::OnlineMaterial;
use crate::refusal::Rejection;
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::*;
use ideapot_wire::MessageCodeWire;

impl Command for GitDocumentRegisterWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

/// The deployment's Git sources for a member of the topic: only the
/// repositories an active grant of the topic names.
#[server]
pub async fn git_sources(topic_id: String) -> Result<GitSourcesWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    ideapot_application::git_sources(&crate::online_material::ports()?, &principal, topic)
        .await
        .map_err(crate::refusal::failed)
}

/// Reads and shows what registering would store; writes nothing.
#[server]
pub async fn preview_git_document(
    request: GitDocumentPreviewRequestWire,
) -> Result<GitDocumentPreviewWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::preview_git_document(
        &crate::online_material::ports()?,
        &principal,
        request,
    )
    .await
    .map_err(crate::refusal::failed)
}

#[server]
pub async fn register_git_document(
    request: GitDocumentRegisterWire,
) -> Result<OnlineMaterialReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| crate::refusal::not_found())?;
    ideapot_application::register_git_document(
        &crate::online_material::ports()?,
        &principal,
        request,
    )
    .await
    .map_err(crate::refusal::failed)
}

// ── The Git branch of the registration form ───────────────────────────────

/// The fields of the Git branch; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GitField {
    Source,
    Repository,
    Path,
    RefKind,
    Reference,
    Title,
}

impl GitField {
    fn slug(self) -> &'static str {
        match self {
            Self::Source => "git-source",
            Self::Repository => "git-repository",
            Self::Path => "git-path",
            Self::RefKind => "git-ref-kind",
            Self::Reference => "git-reference",
            Self::Title => "git-title",
        }
    }

    pub(crate) fn id(self, base: &str) -> String {
        format!("{base}-{}", self.slug())
    }
}

fn kind_token(kind: GitRefKindWire) -> &'static str {
    match kind {
        GitRefKindWire::Branch => "branch",
        GitRefKindWire::Tag => "tag",
        GitRefKindWire::Commit => "commit",
    }
}

fn parse_kind(token: &str) -> Option<GitRefKindWire> {
    [
        GitRefKindWire::Branch,
        GitRefKindWire::Tag,
        GitRefKindWire::Commit,
    ]
    .into_iter()
    .find(|kind| kind_token(*kind) == token)
}

fn kind_label(kind: GitRefKindWire) -> Msg {
    match kind {
        GitRefKindWire::Branch => Msg::GitRefKindBranch,
        GitRefKindWire::Tag => Msg::GitRefKindTag,
        GitRefKindWire::Commit => Msg::GitRefKindCommit,
    }
}

/// The reference as a record or a preview says it was asked for.
pub(crate) fn requested_msg(kind: GitRefKindWire, reference: &str) -> Msg {
    let name = reference.to_owned();
    match kind {
        GitRefKindWire::Branch => Msg::GitRequestedBranch { name },
        GitRefKindWire::Tag => Msg::GitRequestedTag { name },
        GitRefKindWire::Commit => Msg::GitRequestedCommit { commit: name },
    }
}

/// Whether later versions are followed: only a branch is.
pub(crate) fn tracking_msg(kind: GitRefKindWire, reference: &str) -> Msg {
    match kind {
        GitRefKindWire::Branch => Msg::GitTrackingBranch {
            name: reference.to_owned(),
        },
        GitRefKindWire::Tag => Msg::GitNotTrackedTag,
        GitRefKindWire::Commit => Msg::GitNotTrackedCommit,
    }
}

/// The sentence of a path the browser can judge without the operator's
/// configuration.
fn path_message(problem: MessageCodeWire) -> Msg {
    match problem {
        MessageCodeWire::Required { .. } => Msg::GitPathEmpty,
        MessageCodeWire::ControlCharacters { .. } => Msg::GitPathControl,
        MessageCodeWire::TooLong { .. } => Msg::GitPathTooLong,
        other => Msg::Refused(Rejection::of(other)),
    }
}

/// The sentence of a reference the browser can judge.
fn reference_message(problem: MessageCodeWire) -> Msg {
    match problem {
        MessageCodeWire::Required { .. } => Msg::GitRefEmpty,
        MessageCodeWire::ControlCharacters { .. } => Msg::GitRefControl,
        MessageCodeWire::GitRefNameInvalid => Msg::GitRefNameInvalid,
        MessageCodeWire::GitRefCommitInvalid => Msg::GitRefCommitInvalid,
        other => Msg::Refused(Rejection::of(other)),
    }
}

/// What a preview is made for: the fields that decide which document it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitTarget {
    connection: String,
    repository: String,
    path: String,
    ref_kind: GitRefKindWire,
    reference: String,
}

/// A preview and what it was made for; a different target discards it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GitPreviewed {
    target: GitTarget,
    result: GitDocumentPreviewWire,
}

/// What has been entered and the preview it earned.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct GitDraft {
    pub(crate) source: String,
    pub(crate) repository: String,
    pub(crate) path: String,
    pub(crate) ref_kind: Option<GitRefKindWire>,
    pub(crate) reference: String,
    pub(crate) title: String,
    pub(crate) preview: Option<GitPreviewed>,
    /// Whether a preview is being fetched.
    pub(crate) previewing: bool,
    /// Why the preview was refused, in the server's words, shown where the
    /// preview would be.
    pub(crate) preview_problem: Option<Msg>,
    /// The problems the browser found at the last attempt, until corrected.
    pub(crate) issues: Issues<GitField>,
    /// Bumped by every preview and every reset: an answer of an earlier one
    /// settles nothing.
    pub(crate) attempt: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GitEdit {
    Source(String),
    Repository(String),
    Path(String),
    /// The chosen kind's token, empty for no choice.
    RefKind(String),
    Reference(String),
    Title(String),
}

/// What asking for a preview does to the draft.
#[derive(Debug, PartialEq)]
pub(crate) enum GitPreviewStart {
    /// One is already being fetched.
    Busy,
    /// The target is not fit to preview; the first field with a problem.
    Invalid(GitField),
    /// Fetch this target; the answer belongs to `attempt`.
    Go { target: GitTarget, attempt: u64 },
}

impl GitDraft {
    fn target(&self) -> Option<GitTarget> {
        Some(GitTarget {
            connection: self.source.clone(),
            repository: self.repository.clone(),
            path: self.path.clone(),
            ref_kind: self.ref_kind?,
            reference: self.reference.clone(),
        })
    }

    /// A different connection, repository, path or reference discards the
    /// preview made for the earlier ones, and with it the refusal of a
    /// preview; the title is not part of what was previewed.
    pub(crate) fn apply(&mut self, edit: GitEdit) -> GitField {
        let field = match edit {
            GitEdit::Source(text) => {
                if self.source != text {
                    self.repository.clear();
                    self.issues.clear(GitField::Repository);
                }
                self.source = text;
                GitField::Source
            }
            GitEdit::Repository(text) => {
                self.repository = text;
                GitField::Repository
            }
            GitEdit::Path(text) => {
                self.path = text;
                GitField::Path
            }
            GitEdit::RefKind(token) => {
                self.ref_kind = parse_kind(&token);
                GitField::RefKind
            }
            GitEdit::Reference(text) => {
                self.reference = text;
                GitField::Reference
            }
            GitEdit::Title(text) => {
                self.title = text;
                self.issues.clear(GitField::Title);
                return GitField::Title;
            }
        };
        self.issues.clear(field);
        self.preview_problem = None;
        let current = self.target();
        if self
            .preview
            .as_ref()
            .is_some_and(|shown| current.as_ref() != Some(&shown.target))
        {
            self.preview = None;
        }
        field
    }

    /// What a preview needs: a source, a repository, a path and a reference,
    /// every problem at once.
    fn checked(&self) -> Result<GitTarget, Issues<GitField>> {
        let mut issues = Vec::new();
        let mut issue = |field, message| issues.push(Issue { field, message });
        if self.source.is_empty() {
            issue(GitField::Source, Msg::GitChooseSource);
        }
        if self.repository.is_empty() {
            issue(GitField::Repository, Msg::GitChooseRepository);
        }
        if let Some(problem) = git_path_problem(&self.path) {
            issue(GitField::Path, path_message(problem));
        }
        match self.ref_kind {
            None => issue(GitField::RefKind, Msg::GitChooseRefKind),
            Some(kind) => {
                if let Some(problem) = git_reference_problem(kind, &self.reference) {
                    issue(GitField::Reference, reference_message(problem));
                }
            }
        }
        match self.target() {
            Some(target) if issues.is_empty() => Ok(target),
            _ => Err(Issues::new(issues)),
        }
    }

    /// The request that registers what was previewed, as the preview named it
    /// (the server's trimmed path and reference, a commit in lowercase), so
    /// the same preview and title are the same request. Without a title the
    /// browser can judge there is no request.
    pub(crate) fn register_candidate(
        &self,
        topic_id: Uuid,
    ) -> Result<GitDocumentRegisterWire, Issues<GitField>> {
        let none = |field, message| Err(Issues::new(vec![Issue { field, message }]));
        let Some(shown) = &self.preview else {
            return none(GitField::Source, Msg::GitChooseSource);
        };
        if let Some(problem) = online_title_problem(&self.title) {
            return none(
                GitField::Title,
                crate::online_material::title_message(problem),
            );
        }
        let (repository, path, ref_kind, reference, expectation) = match &shown.result {
            GitDocumentPreviewWire::Fetched {
                repository,
                path,
                ref_kind,
                reference,
                sha256,
                commit,
                ..
            } => (
                repository,
                path,
                *ref_kind,
                reference,
                GitExpectationWire::Fetched {
                    sha256: sha256.clone(),
                    commit: commit.clone(),
                },
            ),
            GitDocumentPreviewWire::Unconfirmed {
                repository,
                path,
                ref_kind,
                reference,
                ..
            } => (
                repository,
                path,
                *ref_kind,
                reference,
                GitExpectationWire::Unconfirmed,
            ),
        };
        Ok(GitDocumentRegisterWire {
            topic_id,
            command_id: Uuid::nil(),
            connection: shown.target.connection.clone(),
            repository: repository.clone(),
            path: path.clone(),
            ref_kind,
            reference: reference.clone(),
            title: self.title.clone(),
            expectation,
        })
    }

    /// A confirmed registration leaves nothing of what it was made from: the
    /// next one starts empty.
    pub(crate) fn registered(&mut self) {
        *self = Self {
            attempt: self.attempt + 1,
            ..Self::default()
        };
    }

    /// Whether the member has entered anything that has not been registered:
    /// what the simple view must not hide silently.
    pub(crate) fn holds_input(&self) -> bool {
        self.preview.is_some()
            || self.ref_kind.is_some()
            || [
                &self.source,
                &self.repository,
                &self.path,
                &self.reference,
                &self.title,
            ]
            .into_iter()
            .any(|text| !text.is_empty())
    }
}

/// Starts a preview: every problem of the target at once, or the draft marked
/// as fetching.
pub(crate) fn begin_git_preview(draft: &mut GitDraft) -> GitPreviewStart {
    if draft.previewing {
        return GitPreviewStart::Busy;
    }
    let target = match draft.checked() {
        Ok(target) => target,
        Err(found) => {
            let first = found.first().map_or(GitField::Source, |issue| issue.field);
            draft.issues = found;
            return GitPreviewStart::Invalid(first);
        }
    };
    draft.issues = Issues::none();
    draft.previewing = true;
    draft.preview_problem = None;
    draft.attempt += 1;
    GitPreviewStart::Go {
        target,
        attempt: draft.attempt,
    }
}

/// Settles a preview. An answer of an earlier attempt (the draft was reset
/// since) settles nothing; any other ends the fetching, and one for fields
/// the member has since changed is dropped.
pub(crate) fn finish_git_preview(
    draft: &mut GitDraft,
    attempt: u64,
    target: GitTarget,
    answer: Result<GitDocumentPreviewWire, ServerFnError>,
) -> bool {
    if draft.attempt != attempt {
        return false;
    }
    draft.previewing = false;
    match answer {
        Ok(result) => {
            if draft.target().as_ref() == Some(&target) {
                draft.preview = Some(GitPreviewed { target, result });
            }
        }
        Err(error) => {
            draft.preview = None;
            draft.preview_problem = Some(match failure(&error) {
                Failure::Rejected(refusal) => Msg::Refused(refusal),
                Failure::Conflict => Msg::Refused(Rejection::of(MessageCodeWire::ContextChanged)),
                Failure::Unknown => Msg::OnlinePreviewUnknown,
            });
        }
    }
    true
}

/// Fetches the preview of `target`.
pub(crate) async fn fetch_git_preview(
    topic_id: Uuid,
    target: &GitTarget,
) -> Result<GitDocumentPreviewWire, ServerFnError> {
    preview_git_document(GitDocumentPreviewRequestWire {
        topic_id,
        connection: target.connection.clone(),
        repository: target.repository.clone(),
        path: target.path.clone(),
        ref_kind: target.ref_kind,
        reference: target.reference.clone(),
    })
    .await
}

/// The rule of the 11.4 path prefixes: `/` allows everything, otherwise the
/// path (with its leading `/`) is the prefix or continues it at a `/`.
fn prefix_permits(prefix: &str, path: &str) -> bool {
    let full = format!("/{path}");
    prefix == "/"
        || full
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || prefix.ends_with('/') || rest.starts_with('/'))
}

/// Whether the refreshed source list still permits what a preview was made
/// for. A preview the list no longer permits is not shown, nor is its
/// register action; the registration's retained request is untouched.
fn preview_permitted(sources: &[GitSourceWire], shown: &GitPreviewed) -> bool {
    let (repository, path) = match &shown.result {
        GitDocumentPreviewWire::Fetched {
            repository, path, ..
        }
        | GitDocumentPreviewWire::Unconfirmed {
            repository, path, ..
        } => (repository, path),
    };
    sources
        .iter()
        .filter(|source| source.connection == shown.target.connection)
        .flat_map(|source| source.repositories.iter())
        .filter(|listed| &listed.repository == repository)
        .flat_map(|listed| listed.allowed_prefixes.iter())
        .any(|prefix| prefix_permits(prefix, path))
}

/// The Git branch of the registration, on the page's state: the sources the
/// topic allows are read once the branch is drawn and again with every live
/// `Topic` change (a scope granted or revoked).
#[component]
pub(crate) fn GitBranch(base: String, topic_id: Uuid) -> Element {
    let t = use_text();
    let Some(online) = try_use_context::<OnlineMaterial>() else {
        return rsx! {};
    };
    let topic = topic_id.to_string();
    let live = crate::live_updates::use_minimum(
        Some(topic.clone()),
        crate::topic_frame::CONNECTOR_SCOPE_KINDS,
    );
    // One request of the list on the wire at a time: a burst of live
    // changes makes one trailing read, not a restart per change.
    let flight = crate::live_updates::use_read_flight();
    let sources = use_resource(use_reactive!(|topic| {
        let _live = live();
        let flight = flight.clone();
        async move {
            flight
                .read(0, move || {
                    let topic = topic.clone();
                    async move {
                        git_sources(topic).await.map(|value| {
                            ideapot_wire::ReflectedReadWire::Ready {
                                value,
                                cursor: String::new(),
                            }
                        })
                    }
                })
                .await
                .map(|(value, _)| value)
        }
    }));
    let listed = match &*sources.read_unchecked() {
        None => {
            return rsx! {
                FeedbackMessage {
                    id: "{base}-git-loading",
                    tone: Tone::Info,
                    text: t.get(Msg::GitSourcesLoading).into_owned(),
                }
            }
        }
        Some(Err(_)) => {
            return rsx! {
                FeedbackMessage {
                    id: "{base}-git-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::GitSourcesFailed).into_owned(),
                }
            }
        }
        Some(Ok(listed)) => listed.sources.clone(),
    };
    let draft = (online.git_draft)();
    let busy = draft.previewing || online.git_registering();
    let registering = base.clone();
    rsx! {
        GitFormView {
            base,
            draft,
            sources: listed,
            busy,
            onedit: move |edit| online.edit_git(edit),
            onregister: move |_| online.register_git(registering.clone()),
        }
    }
}

/// The Git branch as drawn: the source, the repository, the path, the
/// reference, the title, the preview of what would be stored and, beside it,
/// the way to register it.
#[component]
pub(crate) fn GitFormView(
    base: String,
    draft: GitDraft,
    sources: Vec<GitSourceWire>,
    busy: bool,
    #[props(default)] onedit: EventHandler<GitEdit>,
    #[props(default)] onregister: EventHandler<()>,
) -> Element {
    let t = use_text();
    if sources.is_empty() {
        return rsx! {
            p { class: "type-meta", "{t.get(Msg::GitNotice)}" }
            p { class: "type-meta", "{t.get(Msg::GitNoSources)}" }
        };
    }
    let error = |field: GitField| {
        draft
            .issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: GitField| field.id(&base);
    let source_options: Vec<(String, String)> = sources
        .iter()
        .map(|source| (source.connection.clone(), source.label.clone()))
        .collect();
    let chosen = sources
        .iter()
        .find(|source| source.connection == draft.source);
    let repository_options: Vec<(String, String)> = chosen
        .into_iter()
        .flat_map(|source| source.repositories.iter())
        .map(|listed| (listed.repository.clone(), listed.repository.clone()))
        .collect();
    let allowed = chosen
        .and_then(|source| {
            source
                .repositories
                .iter()
                .find(|listed| listed.repository == draft.repository)
        })
        .map(|listed| listed.allowed_prefixes.join(", "));
    let kind_options: Vec<(String, String)> = [
        GitRefKindWire::Branch,
        GitRefKindWire::Tag,
        GitRefKindWire::Commit,
    ]
    .into_iter()
    .map(|kind| {
        (
            kind_token(kind).to_owned(),
            t.get(kind_label(kind)).into_owned(),
        )
    })
    .collect();
    let kind_value = draft
        .ref_kind
        .map(kind_token)
        .unwrap_or_default()
        .to_owned();
    rsx! {
        p { class: "type-meta", "{t.get(Msg::GitNotice)}" }
        SelectControl {
            id: id(GitField::Source),
            label: t.get(Msg::GitSourceLabel).into_owned(),
            options: source_options,
            value: draft.source.clone(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(GitField::Source),
            onchange: move |event: FormEvent| onedit.call(GitEdit::Source(event.value())),
        }
        SelectControl {
            id: id(GitField::Repository),
            label: t.get(Msg::GitRepositoryLabel).into_owned(),
            options: repository_options,
            value: draft.repository.clone(),
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(GitField::Repository),
            onchange: move |event: FormEvent| onedit.call(GitEdit::Repository(event.value())),
        }
        if let Some(prefixes) = allowed {
            p { class: "type-meta", {t.get(Msg::GitAllowedPaths { repository: draft.repository.clone(), prefixes }).into_owned()} }
        }
        InputControl {
            id: id(GitField::Path),
            label: t.get(Msg::GitPathLabel).into_owned(),
            value: Some(draft.path.clone()),
            error: error(GitField::Path),
            oninput: move |event: FormEvent| onedit.call(GitEdit::Path(event.value())),
        }
        SelectControl {
            id: id(GitField::RefKind),
            label: t.get(Msg::GitRefKindLabel).into_owned(),
            options: kind_options,
            value: kind_value,
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error: error(GitField::RefKind),
            onchange: move |event: FormEvent| onedit.call(GitEdit::RefKind(event.value())),
        }
        InputControl {
            id: id(GitField::Reference),
            label: t.get(Msg::GitReferenceLabel).into_owned(),
            value: Some(draft.reference.clone()),
            error: error(GitField::Reference),
            oninput: move |event: FormEvent| onedit.call(GitEdit::Reference(event.value())),
        }
        InputControl {
            id: id(GitField::Title),
            label: t.get(Msg::MaterialTitleLabel).into_owned(),
            value: Some(draft.title.clone()),
            error: error(GitField::Title),
            oninput: move |event: FormEvent| onedit.call(GitEdit::Title(event.value())),
        }
        div { class: "action-row",
            ActionControl {
                id: "{base}-git-preview",
                label: t.get(Msg::PreviewGitAction).into_owned(),
                kind: ActionKind::Secondary,
                // The form's own submit (a click or Enter in a field), so the
                // form's `onsubmit` is the one way a preview starts.
                submit: true,
                busy,
                busy_label: t.get(Msg::FetchingAction).into_owned(),
            }
        }
        if let Some(problem) = draft.preview_problem.clone() {
            FeedbackMessage {
                id: "{base}-git-preview-problem",
                tone: Tone::Error,
                text: t.get(problem).into_owned(),
            }
        }
        if let Some(shown) = draft.preview.clone().filter(|shown| preview_permitted(&sources, shown)) {
            section { "data-component": "git-preview", class: "source-record__group",
                h4 { class: "type-label", "{t.get(Msg::PreviewHeading)}" }
                match shown.result.clone() {
                    GitDocumentPreviewWire::Fetched { repository, path, ref_kind, reference, tracked: _, commit, committed_at_micros, blob, source, boundary, collected_at_micros, sha256, format, size_bytes, chars, body } => rsx! {
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineBoundaryLine { boundary }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitRepositoryLine { repository }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitPathLine { path }).into_owned()} }
                        p { class: "source-record__row", {t.get(requested_msg(ref_kind, &reference)).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitPinnedLine { commit }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitCommittedLine { at: utc(committed_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitBlobLine { blob }).into_owned()} }
                        p { class: "source-record__row", {t.get(tracking_msg(ref_kind, &reference)).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", title: "{sha256}", {t.get(Msg::OnlineShaLine { sha: sha256.clone() }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineFormatLine { format, bytes: size_bytes, chars }).into_owned()} }
                        p { class: "type-meta", "{t.get(Msg::GitStoredNote)}" }
                        pre { class: "source-record__body", "{body}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "{base}-git-register",
                                label: t.get(Msg::RegisterGitAction).into_owned(),
                                kind: ActionKind::Primary,
                                busy,
                                busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                onclick: move |_| onregister.call(()),
                            }
                        }
                    },
                    GitDocumentPreviewWire::Unconfirmed { repository, path, ref_kind, reference, source, boundary, collected_at_micros, reason } => rsx! {
                        p { class: "source-record__row", {t.get(Msg::OnlineSourceLine { source }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineBoundaryLine { boundary }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitRepositoryLine { repository }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::GitPathLine { path }).into_owned()} }
                        p { class: "source-record__row", {t.get(requested_msg(ref_kind, &reference)).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCollectedLine { at: utc(collected_at_micros, &t) }).into_owned()} }
                        p { class: "source-record__row", {t.get(Msg::OnlineCouldNotFetch { reason }).into_owned()} }
                        p { class: "type-meta", "{t.get(Msg::GitUnconfirmedNote)}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "{base}-git-register",
                                label: t.get(Msg::RegisterUnconfirmedAction).into_owned(),
                                kind: ActionKind::Secondary,
                                busy,
                                busy_label: t.get(Msg::FormSubmitting).into_owned(),
                                onclick: move |_| onregister.call(()),
                            }
                        }
                    },
                }
            }
        }
    }
}

/// The shortest form of a commit the registrant reads in version lines; the
/// full hex stays in the `title`.
pub(crate) fn short_commit(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// The lines S-05 adds for the registrant of a Git document, between the
/// source's boundary and the collection time: where it lives, what was
/// requested, the commit it was reviewed at, whether later versions are
/// followed and, for a branch whose reviewed commit left it, what that does
/// and does not change. `newer` is whether a newer version is waiting. An
/// unconfirmed document has no commit.
pub(crate) fn record_lines(t: crate::i18n::Text, git: &GitMaterialWire, newer: bool) -> Element {
    rsx! {
        p { class: "source-record__row", {t.get(Msg::GitRepositoryLine { repository: git.repository.clone() }).into_owned()} }
        p { class: "source-record__row", {t.get(Msg::GitPathLine { path: git.path.clone() }).into_owned()} }
        p { class: "source-record__row", {t.get(requested_msg(git.ref_kind, &git.reference)).into_owned()} }
        if let Some(commit) = &git.commit {
            p { class: "source-record__row", {t.get(Msg::GitReviewedLine { commit: commit.clone() }).into_owned()} }
        }
        if let Some(micros) = git.committed_at_micros {
            p { class: "source-record__row", {t.get(Msg::GitCommittedLine { at: utc(micros, &t) }).into_owned()} }
        }
        if let Some(blob) = &git.blob {
            p { class: "source-record__row", title: "{blob}",
                {t.get(Msg::GitBlobPrefixLine { prefix: crate::materials::digest_prefix(blob).to_owned() }).into_owned()}
            }
        }
        if git.commit.is_some() {
            p { class: "source-record__row", {t.get(tracking_msg(git.ref_kind, &git.reference)).into_owned()} }
            if git.ref_kind != GitRefKindWire::Branch {
                p { class: "type-meta", "{t.get(Msg::GitFixedRevisionNote)}" }
            }
        }
        if git.reviewed_at_source == Some(ReviewedAtSourceWire::Unavailable) {
            div { "data-component": "git-reviewed-unavailable", class: "source-record__group",
                p { class: "source-record__row", "{t.get(Msg::GitReviewedUnavailable)}" }
                p { class: "type-meta", "{t.get(Msg::GitReviewedUnavailableNote)}" }
                if !newer {
                    p { class: "type-meta", "{t.get(Msg::GitSameTextNote)}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog's English of the browser's own pre-checks.
    const GIT_CHOOSE_SOURCE: &str = "Choose a Git source.";
    const GIT_CHOOSE_REPOSITORY: &str = "Choose a repository.";
    const GIT_PATH_EMPTY: &str = "Enter the path of the document.";
    const GIT_PATH_CONTROL: &str = "Remove control characters from the path.";
    const GIT_PATH_TOO_LONG: &str = "The path is too long (1024 characters at most).";
    const GIT_CHOOSE_REF_KIND: &str = "Choose a branch, tag or commit.";
    const GIT_REF_EMPTY: &str = "Enter a branch, tag or commit.";
    const GIT_REF_CONTROL: &str = "Remove control characters from the reference.";
    const GIT_REF_NAME_INVALID: &str = "Enter a valid branch or tag name.";
    const GIT_REF_COMMIT_INVALID: &str =
        "Enter the full commit SHA (40 or 64 hexadecimal characters).";
    const GIT_REFRESH_FIXED_REF: &str =
        "This document is pinned to a fixed revision and is not tracked.";
    use crate::command::Retry;
    use ideapot_wire::UiLocale;

    const TOPIC: Uuid = Uuid::from_u128(9);
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    fn sentence(msg: Msg) -> String {
        crate::i18n::Text::new(UiLocale::En).get(msg).into_owned()
    }

    fn fetched() -> GitDocumentPreviewWire {
        GitDocumentPreviewWire::Fetched {
            repository: "team/handbook".into(),
            path: "docs/guide.md".into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            tracked: true,
            commit: COMMIT.into(),
            committed_at_micros: 1_793_523_600_000_000,
            blob: "b".repeat(40),
            source: "Fake Git host".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 1_793_523_700_000_000,
            sha256: "0".repeat(64),
            format: "Markdown".into(),
            size_bytes: 12,
            chars: 12,
            body: "Hello, team".into(),
        }
    }

    fn unconfirmed() -> GitDocumentPreviewWire {
        GitDocumentPreviewWire::Unconfirmed {
            repository: "team/locked".into(),
            path: "docs/plan.md".into(),
            ref_kind: GitRefKindWire::Tag,
            reference: "v1".into(),
            source: "Fake Git host".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 1_793_523_700_000_000,
            reason: "The source has no document at this address".into(),
        }
    }

    /// A draft that names `team/handbook` `docs/guide.md` at branch `main`,
    /// with the preview it earned.
    fn ready() -> GitDraft {
        let mut draft = GitDraft::default();
        draft.apply(GitEdit::Source("fake-git".into()));
        draft.apply(GitEdit::Repository("team/handbook".into()));
        draft.apply(GitEdit::Path("docs/guide.md".into()));
        draft.apply(GitEdit::RefKind("branch".into()));
        draft.apply(GitEdit::Reference("main".into()));
        draft.apply(GitEdit::Title("Guide".into()));
        draft.preview = Some(GitPreviewed {
            target: draft.target().unwrap(),
            result: fetched(),
        });
        draft
    }

    #[test]
    fn the_browsers_sentences_are_the_catalogs() {
        for (msg, wire) in [
            (Msg::GitChooseSource, GIT_CHOOSE_SOURCE),
            (Msg::GitChooseRepository, GIT_CHOOSE_REPOSITORY),
            (Msg::GitPathEmpty, GIT_PATH_EMPTY),
            (Msg::GitPathControl, GIT_PATH_CONTROL),
            (Msg::GitPathTooLong, GIT_PATH_TOO_LONG),
            (Msg::GitChooseRefKind, GIT_CHOOSE_REF_KIND),
            (Msg::GitRefEmpty, GIT_REF_EMPTY),
            (Msg::GitRefControl, GIT_REF_CONTROL),
            (Msg::GitRefNameInvalid, GIT_REF_NAME_INVALID),
            (Msg::GitRefCommitInvalid, GIT_REF_COMMIT_INVALID),
            (Msg::GitFixedRevisionNote, GIT_REFRESH_FIXED_REF),
        ] {
            assert_eq!(sentence(msg), wire);
        }
        // Every problem the wire can name has its catalog sentence.
        for problem in [
            git_path_problem(""),
            git_path_problem("a\n"),
            git_path_problem(&"a".repeat(GIT_MAX_PATH_CHARS + 1)),
        ] {
            let problem = problem.expect("a problem");
            assert!(
                !matches!(path_message(problem), Msg::Refused(_)),
                "{problem:?}"
            );
        }
        for problem in [
            git_reference_problem(GitRefKindWire::Branch, ""),
            git_reference_problem(GitRefKindWire::Branch, "a\nb"),
            git_reference_problem(GitRefKindWire::Branch, "a..b"),
            git_reference_problem(GitRefKindWire::Commit, "0123abc"),
        ] {
            let problem = problem.expect("a problem");
            assert!(
                !matches!(reference_message(problem), Msg::Refused(_)),
                "{problem:?}"
            );
        }
        // Any other code is worded from the catalog by its code.
        assert_eq!(
            path_message(MessageCodeWire::GitNotAllowed),
            Msg::Refused(Rejection::of(MessageCodeWire::GitNotAllowed))
        );
    }

    #[test]
    fn a_preview_reports_every_problem_at_once_in_screen_order() {
        let found = GitDraft::default().checked().unwrap_err();
        assert_eq!(found.len(), 4);
        assert_eq!(
            found.first().map(|issue| issue.field),
            Some(GitField::Source),
            "the focus goes to the source"
        );
        for (field, wire) in [
            (GitField::Source, GIT_CHOOSE_SOURCE),
            (GitField::Repository, GIT_CHOOSE_REPOSITORY),
            (GitField::Path, GIT_PATH_EMPTY),
            (GitField::RefKind, GIT_CHOOSE_REF_KIND),
        ] {
            assert_eq!(sentence(found.message_of(field).cloned().unwrap()), wire);
        }
        // A reference is judged by the kind chosen: the name rules, then the full id.
        for (kind, text, wire) in [
            (GitRefKindWire::Branch, "", GIT_REF_EMPTY),
            (GitRefKindWire::Branch, "a..b", GIT_REF_NAME_INVALID),
            (GitRefKindWire::Tag, "v1.lock", GIT_REF_NAME_INVALID),
            (GitRefKindWire::Commit, "0123abc", GIT_REF_COMMIT_INVALID),
            (GitRefKindWire::Branch, "a\nb", GIT_REF_CONTROL),
        ] {
            let mut draft = ready();
            draft.apply(GitEdit::RefKind(kind_token(kind).into()));
            draft.apply(GitEdit::Reference(text.into()));
            let found = draft.checked().unwrap_err();
            assert_eq!(
                sentence(found.message_of(GitField::Reference).cloned().unwrap()),
                wire,
                "{kind:?} {text:?}"
            );
        }
        // Control characters are judged before trimming; a long path is too long.
        let mut draft = ready();
        draft.apply(GitEdit::Path(" docs/a\n".into()));
        assert_eq!(
            sentence(
                draft
                    .checked()
                    .unwrap_err()
                    .message_of(GitField::Path)
                    .cloned()
                    .unwrap()
            ),
            GIT_PATH_CONTROL
        );
        draft.apply(GitEdit::Path("a".repeat(GIT_MAX_PATH_CHARS + 1)));
        assert_eq!(
            sentence(
                draft
                    .checked()
                    .unwrap_err()
                    .message_of(GitField::Path)
                    .cloned()
                    .unwrap()
            ),
            GIT_PATH_TOO_LONG
        );
        // Positive control: a full commit id is the reference of a commit.
        let mut draft = ready();
        draft.apply(GitEdit::RefKind("commit".into()));
        draft.apply(GitEdit::Reference(COMMIT.into()));
        assert!(draft.checked().is_ok());
    }

    #[test]
    fn a_different_connection_repository_path_or_reference_drops_the_preview_and_a_title_does_not()
    {
        let mut draft = ready();
        draft.preview_problem = Some(Msg::OnlinePreviewUnknown);
        draft.apply(GitEdit::Title("Another".into()));
        assert!(draft.preview.is_some(), "a title is not what was previewed");
        assert!(draft.preview_problem.is_some());
        // The same value typed again is still the preview's.
        draft.apply(GitEdit::Path("docs/guide.md".into()));
        assert!(draft.preview.is_some());
        for edit in [
            GitEdit::Source("other".into()),
            GitEdit::Repository("team/other".into()),
            GitEdit::Path("docs/other.md".into()),
            GitEdit::RefKind("tag".into()),
            GitEdit::Reference("dev".into()),
        ] {
            let mut draft = ready();
            draft.preview_problem = Some(Msg::OnlinePreviewUnknown);
            draft.apply(edit.clone());
            assert!(draft.preview.is_none(), "{edit:?}");
            assert!(draft.preview_problem.is_none(), "{edit:?}");
        }
        // A new source has no repository of the old one's.
        let mut draft = ready();
        draft.apply(GitEdit::Source("other".into()));
        assert!(draft.repository.is_empty());
        // An edit corrects the field's own problem only.
        let mut draft = GitDraft::default();
        let _ = begin_git_preview(&mut draft);
        assert_eq!(draft.issues.len(), 4);
        draft.apply(GitEdit::Path("docs/guide.md".into()));
        assert_eq!(draft.issues.len(), 3);
        assert!(draft.issues.message_of(GitField::Path).is_none());
    }

    #[test]
    fn a_late_preview_of_changed_or_reset_fields_is_not_published() {
        let mut draft = GitDraft::default();
        for edit in [
            GitEdit::Source("fake-git".into()),
            GitEdit::Repository("team/handbook".into()),
            GitEdit::Path("docs/guide.md".into()),
            GitEdit::RefKind("branch".into()),
            GitEdit::Reference("main".into()),
        ] {
            draft.apply(edit);
        }
        let GitPreviewStart::Go { target, attempt } = begin_git_preview(&mut draft) else {
            panic!("a preview starts");
        };
        assert!(draft.previewing);
        assert_eq!(
            begin_git_preview(&mut draft),
            GitPreviewStart::Busy,
            "one at a time"
        );
        // The member changed the path meanwhile: the answer ends the fetching and shows nothing.
        draft.apply(GitEdit::Path("docs/other.md".into()));
        assert!(finish_git_preview(
            &mut draft,
            attempt,
            target.clone(),
            Ok(fetched())
        ));
        assert!(!draft.previewing);
        assert!(draft.preview.is_none());
        // An answer of an attempt before a reset settles nothing.
        draft.apply(GitEdit::Path("docs/guide.md".into()));
        let GitPreviewStart::Go { target, attempt } = begin_git_preview(&mut draft) else {
            panic!("a preview starts");
        };
        draft.registered();
        assert!(!finish_git_preview(
            &mut draft,
            attempt,
            target,
            Ok(fetched())
        ));
        assert_eq!(draft.preview, None);
        assert!(!draft.previewing);
    }

    #[test]
    fn a_refused_preview_says_why_in_the_servers_words() {
        let mut draft = ready();
        draft.preview = None;
        let GitPreviewStart::Go { target, attempt } = begin_git_preview(&mut draft) else {
            panic!("a preview starts");
        };
        let refused = crate::test_support::coded(MessageCodeWire::GitNotAllowed);
        finish_git_preview(&mut draft, attempt, target, Err(refused));
        assert_eq!(
            draft.preview_problem,
            Some(Msg::Refused(Rejection::of(MessageCodeWire::GitNotAllowed)))
        );
        assert!(draft.preview.is_none());
        // A request that never got an answer is the one unknown line.
        let GitPreviewStart::Go { target, attempt } = begin_git_preview(&mut draft) else {
            panic!("a preview starts");
        };
        let lost =
            ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()));
        finish_git_preview(&mut draft, attempt, target, Err(lost));
        assert_eq!(draft.preview_problem, Some(Msg::OnlinePreviewUnknown));
    }

    #[test]
    fn the_request_is_made_from_the_preview_and_keeps_its_identity_while_the_input_is_the_same() {
        let draft = ready();
        let request = draft.register_candidate(TOPIC).unwrap();
        assert_eq!(request.connection, "fake-git");
        assert_eq!(request.repository, "team/handbook");
        assert_eq!(request.path, "docs/guide.md");
        assert_eq!(request.ref_kind, GitRefKindWire::Branch);
        assert_eq!(request.reference, "main");
        assert_eq!(request.title, "Guide");
        assert_eq!(
            request.expectation,
            GitExpectationWire::Fetched {
                sha256: "0".repeat(64),
                commit: COMMIT.into(),
            },
            "the document and the commit the member saw"
        );
        // A document that could not be read is registered as unconfirmed.
        let mut other = ready();
        other.preview = Some(GitPreviewed {
            target: other.target().unwrap(),
            result: unconfirmed(),
        });
        let request = other.register_candidate(TOPIC).unwrap();
        assert_eq!(request.expectation, GitExpectationWire::Unconfirmed);
        assert_eq!(request.repository, "team/locked", "what the preview named");

        let mut retry = Retry::<GitDocumentRegisterWire>::new();
        let first = retry
            .submit(0, |_| draft.register_candidate(TOPIC).unwrap())
            .unwrap();
        retry.failed(&Failure::Unknown);
        // Unknown outcome: only the recovery sends, with the exact request.
        assert_eq!(
            retry.submit(0, |_| draft.register_candidate(TOPIC).unwrap()),
            None
        );
        assert_eq!(retry.recover(), Some(first.clone()));
        // A refusal that recorded nothing keeps the identity for the same
        // request and a changed title is a new command.
        retry.failed(&Failure::Rejected(Rejection::of(MessageCodeWire::Denied)));
        let same = retry
            .submit(0, |_| draft.register_candidate(TOPIC).unwrap())
            .unwrap();
        assert_eq!(same.command_id, first.command_id);
        retry.failed(&Failure::Rejected(Rejection::of(MessageCodeWire::Denied)));
        let mut retitled = ready();
        retitled.apply(GitEdit::Title("Another".into()));
        let changed = retry
            .submit(0, |_| retitled.register_candidate(TOPIC).unwrap())
            .unwrap();
        assert_ne!(changed.command_id, first.command_id);
        // A reload keeps an unknown request and forgets a conflicted one.
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        assert_eq!(retry.recover(), Some(changed));
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert!(retry.request.is_none());
    }

    #[test]
    fn registering_needs_a_preview_and_a_title_the_browser_can_judge() {
        let mut draft = ready();
        draft.apply(GitEdit::Title("  ".into()));
        let found = draft.register_candidate(TOPIC).unwrap_err();
        assert_eq!(
            sentence(found.message_of(GitField::Title).cloned().unwrap()),
            "Enter a material title."
        );
        draft.apply(GitEdit::Title("a".repeat(ONLINE_TITLE_MAX_CHARS + 1)));
        assert_eq!(
            sentence(
                draft
                    .register_candidate(TOPIC)
                    .unwrap_err()
                    .message_of(GitField::Title)
                    .cloned()
                    .unwrap()
            ),
            "The material title is too long (200 characters at most)."
        );
        let mut empty = GitDraft::default();
        empty.apply(GitEdit::Title("Guide".into()));
        assert!(empty.register_candidate(TOPIC).is_err());
    }

    #[test]
    fn a_confirmed_registration_leaves_an_empty_draft_that_ignores_earlier_answers() {
        let mut draft = ready();
        draft.previewing = true;
        let before = draft.attempt;
        draft.registered();
        assert_eq!(
            draft,
            GitDraft {
                attempt: before + 1,
                ..GitDraft::default()
            }
        );
    }

    #[test]
    fn only_entered_input_is_held() {
        assert!(!GitDraft::default().holds_input());
        let mut draft = GitDraft::default();
        draft.apply(GitEdit::Path("docs/guide.md".into()));
        assert!(draft.holds_input());
        assert!(ready().holds_input());
        let mut done = ready();
        done.registered();
        assert!(!done.holds_input());
    }

    #[test]
    fn the_prefix_rule_is_the_scopes() {
        for (prefix, path, expected) in [
            ("/", "docs/guide.md", true),
            ("/docs/", "docs/guide.md", true),
            ("/docs", "docs/guide.md", true),
            ("/docs", "docs", true),
            ("/docs", "docsX/a.md", false),
            ("/docs/", "secret/keys.md", false),
            ("/docs/sub/", "docs/guide.md", false),
        ] {
            assert_eq!(prefix_permits(prefix, path), expected, "{prefix} {path}");
        }
    }

    fn sources() -> Vec<GitSourceWire> {
        vec![GitSourceWire {
            connection: "fake-git".into(),
            label: "Fake Git host".into(),
            repositories: vec![GitRepositoryWire {
                repository: "team/handbook".into(),
                allowed_prefixes: vec!["/docs/".into()],
            }],
        }]
    }

    #[derive(Clone, PartialEq)]
    struct ViewShown {
        draft: GitDraft,
        sources: Vec<GitSourceWire>,
        locale: UiLocale,
    }

    #[component]
    fn ViewHarness(shown: ViewShown) -> Element {
        use_context_provider(|| shown.locale);
        rsx! {
            GitFormView {
                base: "register-material",
                draft: shown.draft.clone(),
                sources: shown.sources.clone(),
                busy: false,
            }
        }
    }

    fn render(draft: GitDraft, sources: Vec<GitSourceWire>, locale: UiLocale) -> String {
        let mut vdom = VirtualDom::new_with_props(
            ViewHarness,
            ViewHarnessProps {
                shown: ViewShown {
                    draft,
                    sources,
                    locale,
                },
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_preview_action_is_the_forms_only_submit() {
        for html in [
            render(GitDraft::default(), sources(), UiLocale::En),
            render(ready(), sources(), UiLocale::En),
        ] {
            let at = html
                .find("id=\"register-material-git-preview\"")
                .unwrap_or_else(|| panic!("{html}"));
            let start = html[..at].rfind("<button").expect("a button");
            let end = at + html[at..].find('>').expect("its tag ends");
            assert!(html[start..end].contains("type=\"submit\""), "{html}");
            assert_eq!(
                html.matches("type=\"submit\"").count(),
                1,
                "registering is a deliberate click, never what Enter does: {html}"
            );
        }
    }

    #[test]
    fn the_branch_names_its_controls_and_says_when_nothing_is_allowed() {
        let html = render(GitDraft::default(), sources(), UiLocale::En);
        for label in [
            "Git source",
            "Repository",
            "Path",
            "Reference kind",
            "Reference",
            "Material title",
        ] {
            assert!(
                html.contains(&format!("{label}</label>")),
                "{label}: {html}"
            );
        }
        for text in ["Branch", "Tag", "Commit", "Preview Git document"] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(
            html.contains("id=\"register-material-git-source\""),
            "{html}"
        );
        assert!(
            !html.contains("data-component=\"git-preview\""),
            "no preview before one is made: {html}"
        );
        let empty = render(GitDraft::default(), vec![], UiLocale::En);
        assert!(
            empty.contains("No Git sources are allowed for this topic. A sharing administrator can allow them."),
            "{empty}"
        );
        assert!(!empty.contains("Preview Git document"), "{empty}");
        // The paths a repository allows are said once it is chosen.
        let mut draft = GitDraft::default();
        draft.apply(GitEdit::Source("fake-git".into()));
        draft.apply(GitEdit::Repository("team/handbook".into()));
        let html = render(draft, sources(), UiLocale::En);
        assert!(
            html.contains("Allowed paths in team/handbook: /docs/"),
            "{html}"
        );
    }

    #[test]
    fn a_fetched_preview_says_what_will_be_stored_and_registers_it() {
        let html = render(ready(), sources(), UiLocale::En);
        assert!(html.contains("data-component=\"git-preview\""), "{html}");
        for line in [
            "Source: Fake Git host",
            "Source boundary: Connection-internal document",
            "Repository: team/handbook",
            "Path: docs/guide.md",
            "Requested: branch main",
            &format!("Pinned commit: {COMMIT}"),
            "Committed at: ",
            &format!("Blob: {}", "b".repeat(40)),
            "Tracking: branch main — newer commits are only observed, never adopted automatically.",
            "Collected at: ",
            &format!("SHA-256: {}", "0".repeat(64)),
            "Format: Markdown · 12 bytes · 12 characters",
            "What will be stored: the repository, the path, the reference, the pinned commit, the collection time and the text copy below.",
            "Hello, team",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(
            html.contains("id=\"register-material-git-register\""),
            "{html}"
        );
        assert!(html.contains("Register Git document"), "{html}");
        assert!(!html.contains("Register as unconfirmed"), "{html}");
        // A tag and a commit are not tracked.
        for (kind, reference, line) in [
            (
                GitRefKindWire::Tag,
                "v1",
                "Not tracked: registered at a tag.",
            ),
            (
                GitRefKindWire::Commit,
                COMMIT,
                "Not tracked: registered at a commit.",
            ),
        ] {
            let mut draft = ready();
            if let Some(shown) = &mut draft.preview {
                if let GitDocumentPreviewWire::Fetched {
                    ref_kind,
                    reference: named,
                    tracked,
                    ..
                } = &mut shown.result
                {
                    *ref_kind = kind;
                    *named = reference.into();
                    *tracked = false;
                }
            }
            let html = render(draft, sources(), UiLocale::En);
            assert!(html.contains(line), "{line}: {html}");
            assert!(!html.contains("Tracking: branch"), "{html}");
        }
    }

    #[test]
    fn an_unconfirmed_preview_says_why_and_offers_only_the_unconfirmed_registration() {
        let mut draft = ready();
        draft.preview = Some(GitPreviewed {
            target: draft.target().unwrap(),
            result: GitDocumentPreviewWire::Unconfirmed {
                repository: "team/handbook".into(),
                path: "docs/guide.md".into(),
                ref_kind: GitRefKindWire::Branch,
                reference: "main".into(),
                source: "Fake Git host".into(),
                boundary: "Connection-internal document".into(),
                collected_at_micros: 1_793_523_700_000_000,
                reason: "The path is not a regular file (a directory, symbolic link or submodule)"
                    .into(),
            },
        });
        let html = render(draft, sources(), UiLocale::En);
        assert!(html.contains("data-component=\"git-preview\""), "{html}");
        assert!(
            html.contains("Could not fetch: The path is not a regular file (a directory, symbolic link or submodule)."),
            "{html}"
        );
        assert!(html.contains("Register as unconfirmed"), "{html}");
        assert!(!html.contains("Register Git document"), "{html}");
        assert!(!html.contains("Pinned commit"), "{html}");
        assert!(!html.contains("Tracking:"), "{html}");
        assert!(
            html.contains("The material is marked unconfirmed and is never offered as evidence or AI context."),
            "{html}"
        );
    }

    #[test]
    fn a_preview_the_refreshed_sources_no_longer_permit_is_not_shown() {
        // The grant was narrowed to another path: neither the preview nor its action is drawn.
        let mut narrowed = sources();
        narrowed[0].repositories[0].allowed_prefixes = vec!["/other/".into()];
        let html = render(ready(), narrowed, UiLocale::En);
        assert!(!html.contains("data-component=\"git-preview\""), "{html}");
        assert!(!html.contains("Register Git document"), "{html}");
        let mut gone = sources();
        gone[0].connection = "another".into();
        let html = render(ready(), gone, UiLocale::En);
        assert!(!html.contains("data-component=\"git-preview\""), "{html}");
    }

    #[test]
    fn the_branch_and_its_preview_are_korean_in_the_korean_locale() {
        let html = render(ready(), sources(), UiLocale::Ko);
        for text in [
            "Git 출처",
            "저장소",
            "경로",
            "참조 종류",
            "Git 문서 미리보기",
            "요청: 브랜치 main",
            &format!("고정된 커밋: {COMMIT}"),
            "Git 문서 등록",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("Pinned commit"), "{html}");
        let problems = GitDraft {
            issues: GitDraft::default().checked().unwrap_err(),
            ..GitDraft::default()
        };
        let html = render(problems, sources(), UiLocale::Ko);
        assert!(html.contains("Git 출처를 고르세요."), "{html}");
        assert!(html.contains("문서의 경로를 입력하세요."), "{html}");
    }

    #[test]
    fn the_problems_are_drawn_on_their_fields() {
        let draft = GitDraft {
            issues: GitDraft::default().checked().unwrap_err(),
            ..GitDraft::default()
        };
        let html = render(draft, sources(), UiLocale::En);
        for (id, text) in [
            ("register-material-git-source", GIT_CHOOSE_SOURCE),
            ("register-material-git-repository", GIT_CHOOSE_REPOSITORY),
            ("register-material-git-path", GIT_PATH_EMPTY),
            ("register-material-git-ref-kind", GIT_CHOOSE_REF_KIND),
        ] {
            assert!(html.contains(&format!("id=\"{id}-error\"")), "{id}: {html}");
            assert!(html.contains(text), "{text}: {html}");
        }
    }

    #[test]
    fn the_record_lines_follow_what_was_registered() {
        let git = GitMaterialWire {
            repository: "team/handbook".into(),
            path: "docs/guide.md".into(),
            ref_kind: GitRefKindWire::Branch,
            reference: "main".into(),
            tracked: true,
            commit: Some(COMMIT.into()),
            committed_at_micros: Some(1_793_523_600_000_000),
            blob: Some("b".repeat(40)),
            reviewed_at_source: None,
        };
        #[component]
        fn Lines(git: GitMaterialWire, newer: bool) -> Element {
            use_context_provider(|| UiLocale::En);
            let t = use_text();
            record_lines(t, &git, newer)
        }
        let render_lines = |git: GitMaterialWire, newer: bool| {
            let mut vdom = VirtualDom::new_with_props(Lines, LinesProps { git, newer });
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let html = render_lines(git.clone(), false);
        for line in [
            "Repository: team/handbook",
            "Path: docs/guide.md",
            "Requested: branch main",
            &format!("Reviewed commit: {COMMIT}"),
            "Committed at: ",
            &format!("Blob: {}…", "b".repeat(12)),
            "Tracking: branch main",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        // Unconfirmed: nothing was pinned, so there is no commit and no tracking line.
        let html = render_lines(
            GitMaterialWire {
                commit: None,
                committed_at_micros: None,
                blob: None,
                ..git.clone()
            },
            false,
        );
        assert!(html.contains("Requested: branch main"), "{html}");
        for absent in ["Reviewed commit", "Committed at", "Blob", "Tracking"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        let html = render_lines(
            GitMaterialWire {
                ref_kind: GitRefKindWire::Tag,
                reference: "v1".into(),
                tracked: false,
                ..git.clone()
            },
            false,
        );
        assert!(html.contains("Not tracked: registered at a tag."), "{html}");
        assert!(
            html.contains("This document is pinned to a fixed revision and is not tracked."),
            "{html}"
        );
        assert!(!html.contains("git-reviewed-unavailable"), "{html}");

        // The reviewed commit left the branch: the line, why nothing changed
        // and no promise to adopt (none may be offered); the same-text
        // sentence only while no newer text waits.
        let gone = GitMaterialWire {
            reviewed_at_source: Some(ReviewedAtSourceWire::Unavailable),
            ..git.clone()
        };
        let html = render_lines(gone.clone(), false);
        for line in [
            "Reviewed version unavailable at the source",
            "The stored copy, the version in use and its citations are unchanged.",
            "The tracked branch still has the same text.",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(!html.contains("pinned to a fixed revision"), "{html}");
        assert!(!html.contains("still adopt"), "{html}");
        let html = render_lines(gone, true);
        assert!(
            html.contains("Reviewed version unavailable at the source"),
            "{html}"
        );
        assert!(!html.contains("still has the same text"), "{html}");
        let html = render_lines(
            GitMaterialWire {
                reviewed_at_source: Some(ReviewedAtSourceWire::Reachable),
                ..git
            },
            false,
        );
        assert!(!html.contains("unavailable"), "{html}");
    }

    #[test]
    fn the_reviewed_state_reads_in_korean() {
        #[component]
        fn Lines(git: GitMaterialWire) -> Element {
            use_context_provider(|| UiLocale::Ko);
            let t = use_text();
            record_lines(t, &git, false)
        }
        let mut vdom = VirtualDom::new_with_props(
            Lines,
            LinesProps {
                git: GitMaterialWire {
                    repository: "team/handbook".into(),
                    path: "docs/guide.md".into(),
                    ref_kind: GitRefKindWire::Branch,
                    reference: "main".into(),
                    tracked: true,
                    commit: Some(COMMIT.into()),
                    committed_at_micros: Some(1_793_523_600_000_000),
                    blob: None,
                    reviewed_at_source: Some(ReviewedAtSourceWire::Unavailable),
                },
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        for line in [
            "원본에서 검토한 버전을 찾을 수 없습니다",
            "추적 중인 브랜치의 글은 여전히 같습니다.",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(!html.contains("Reviewed version unavailable"), "{html}");
    }
}
