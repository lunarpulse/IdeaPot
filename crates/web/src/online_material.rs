// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-05 online material: the allowed sources, the no-write preview and the
//! register command, whose retained request lives in a controller owned by
//! the workbench page (never by the `<details>` form), so live refreshes, a
//! reload and the form coming and going cannot drop it. The form reads the
//! controller from context; the recovery of an unknown outcome sits outside
//! the form and sends the exact retained request again.
use crate::command::{
    failure, use_controller, Command, Controller, Failure, OutcomeLine, Recovery, RecoveryWording,
    CONFLICT,
};
use crate::workbench::{utc, Choice, FieldError, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::*;

/// The registration radio of the S-05 material form.
pub(crate) const ONLINE_INPUT: &str = "Online material";
pub(crate) const SOURCE: &str = "Online source";
pub(crate) const ADDRESS: &str = "Address";
pub(crate) const TITLE: &str = "Material title";
const SCOPE: &str = "online-material";
const NOTICE: &str = "Online material is fetched from an allowed source when you preview it and again when you register it. Only you can see it. It cannot be shared yet and is never sent to the AI.";
const NO_SOURCES: &str = "No online sources are configured for this deployment.";
const STORED_NOTE: &str = "What will be stored: the address, the source, the collection time, the version and the text copy below.";
const UNCONFIRMED_NOTE: &str = "What will be stored: the address, the source, the collection time and this reason. The material is marked unconfirmed and is never offered as evidence or AI context.";
const REGISTERED: &str = "Online material registered.";
const PREVIEW_UNKNOWN: &str = "The preview could not be completed. Try again.";
const UNKNOWN: &str = "Outcome unknown: the online material may have been registered.";
const RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry sends the same request again; nothing is registered twice.",
    label: "Retry registering the online material",
    busy: "Retrying…",
};

const IMPORT_SCOPE: &str = "online-import";
const IMPORT_UNKNOWN: &str = "Outcome unknown: the import may have been recorded.";
const IMPORT_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry sends the same request again; nothing is imported twice.",
    label: "Retry importing the online material",
    busy: "Retrying…",
};

impl Command for ImportOnlineMaterialAgainRequestWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

impl Command for OnlineMaterialRegisterWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(mut self, command_id: Uuid) -> Self {
        self.command_id = command_id;
        self
    }
}

#[cfg(feature = "server")]
fn ports<'a>() -> Result<ideapot_application::ConnectorPorts<'a>, ServerFnError> {
    let state = crate::app_state::app_state();
    let missing = || ServerFnError::new("unavailable");
    Ok(ideapot_application::ConnectorPorts {
        commit: state.topic_commit.as_deref().ok_or_else(missing)?,
        reads: state.workbench_read.as_deref().ok_or_else(missing)?,
        access: state.topic_access.as_deref().ok_or_else(missing)?,
        fetch: state.connector.as_deref().ok_or_else(missing)?,
        ids: state.id_port.as_ref(),
        content: state.topic_content.as_deref().ok_or_else(missing)?,
        admission: ideapot_application::connector_admission(),
        clock: state.clock_port.as_ref(),
    })
}

/// The deployment's allowed sources for a member of the topic.
#[server]
pub async fn online_sources(topic_id: String) -> Result<OnlineSourcesWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::online_sources(&ports()?, &principal, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// Fetches and shows what registering would store; writes nothing.
#[server]
pub async fn preview_online_material(
    request: OnlineMaterialPreviewRequestWire,
) -> Result<OnlineMaterialPreviewWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::preview_online_material(&ports()?, &principal, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn register_online_material(
    request: OnlineMaterialRegisterWire,
) -> Result<OnlineMaterialReceiptWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::register_online_material(&ports()?, &principal, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// Imports an unconfirmed online material again; a failed fetch is a normal
/// answer that changed nothing.
#[server]
pub async fn import_online_material_again(
    request: ImportOnlineMaterialAgainRequestWire,
) -> Result<ImportOnlineMaterialAgainWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::import_online_material_again(&ports()?, &principal, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// The sentence of a refusal that is an authorization failure.
const UNAVAILABLE: &str = "Topic unavailable";

/// Whether a failed register request is a definitive refusal of the request
/// itself, after which the next attempt is a new command. A conflict resets on
/// reload; an unauthorized or unavailable topic leaves the original request
/// unresolved.
fn resets_identity(failure: &Failure) -> bool {
    matches!(failure, Failure::Rejected(text) if text != UNAVAILABLE)
}

/// A preview answers the connection and address it was requested for; it is
/// shown only while the fields still hold exactly those.
fn preview_is_current(requested: (&str, &str), current: (&str, &str)) -> bool {
    requested == current
}

/// A preview and what it was made for; a different connection or address
/// discards it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Previewed {
    connection: String,
    address: String,
    result: OnlineMaterialPreviewWire,
}

/// The page-owned state of the online-material form.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct OnlineMaterial {
    pub(crate) topic_id: Uuid,
    pub(crate) command: Controller<OnlineMaterialRegisterWire>,
    preview: Signal<Option<Previewed>>,
    previewing: Signal<bool>,
    send: Callback<OnlineMaterialRegisterWire>,
    fetch: Callback<(String, String)>,
    /// The import-again controller: one retained request for the page.
    pub(crate) import: Controller<ImportOnlineMaterialAgainRequestWire>,
    send_import: Callback<ImportOnlineMaterialAgainRequestWire>,
}

/// Owns the controller, the preview and the send paths in the calling
/// (page-level) component and offers them to the forms below it.
pub(crate) fn use_online_material(
    topic_id: Uuid,
    reload_generation: u64,
    revision: Signal<u64>,
) -> OnlineMaterial {
    let command = use_controller::<OnlineMaterialRegisterWire>(reload_generation);
    let import = use_controller::<ImportOnlineMaterialAgainRequestWire>(reload_generation);
    let send_import = use_callback(move |request: ImportOnlineMaterialAgainRequestWire| {
        import.sending();
        let mut revision = revision;
        spawn(async move {
            let sent = import_online_material_again(request).await;
            let resets = sent
                .as_ref()
                .err()
                .is_some_and(|error| resets_identity(&failure(error)));
            match import.settle(sent, CONFLICT) {
                // The answer is final either way: a failed fetch changed
                // nothing and is a result line, not a retained request.
                Some(answer) => match (answer.outcome, answer.version, answer.reason) {
                    (ImportOnlineOutcomeWire::Imported, Some(version), _) => {
                        import.report(true, online_imported(version));
                        revision += 1;
                    }
                    (_, _, Some(reason)) => {
                        import.report(false, online_still_unconfirmed(&reason));
                    }
                    _ => import.report(false, PREVIEW_UNKNOWN.into()),
                },
                None => {
                    let mut retained = import.retry;
                    if resets {
                        let settled = retained.peek().clone();
                        if !settled.unknown && !settled.conflicted {
                            retained.write().request = None;
                        }
                    } else if !retained.peek().conflicted {
                        retained.write().failed(&Failure::Unknown);
                    }
                }
            }
        });
    });
    let mut preview = use_signal(|| None::<Previewed>);
    let mut previewing = use_signal(|| false);
    let send = use_callback(move |request: OnlineMaterialRegisterWire| {
        command.sending();
        let mut revision = revision;
        spawn(async move {
            let sent = register_online_material(request).await;
            let resets = sent
                .as_ref()
                .err()
                .is_some_and(|error| resets_identity(&failure(error)));
            if command.settle(sent, CONFLICT).is_some() {
                preview.set(None);
                command.report(true, REGISTERED.into());
                revision += 1;
            } else {
                // A definitive refusal other than a conflict forgets the
                // command: the next attempt is a new one. An unknown outcome,
                // and an authorization failure (which says nothing about
                // whether the original was recorded), keep the exact request
                // for the recovery.
                let mut retained = command.retry;
                if resets {
                    let settled = retained.peek().clone();
                    if !settled.unknown && !settled.conflicted {
                        retained.write().request = None;
                    }
                } else if !retained.peek().conflicted {
                    retained.write().failed(&Failure::Unknown);
                }
            }
        });
    });
    let fetch = use_callback(move |(connection, address): (String, String)| {
        command.sending();
        previewing.set(true);
        spawn(async move {
            let request = OnlineMaterialPreviewRequestWire {
                topic_id,
                connection: connection.clone(),
                address: address.clone(),
            };
            match preview_online_material(request).await {
                // An answer for fields the member has since changed is dropped.
                Ok(result) => {
                    let current = (
                        command
                            .fields
                            .peek()
                            .get(SOURCE)
                            .cloned()
                            .unwrap_or_default(),
                        command
                            .fields
                            .peek()
                            .get(ADDRESS)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    if preview_is_current((&connection, &address), (&current.0, &current.1)) {
                        preview.set(Some(Previewed {
                            connection,
                            address,
                            result,
                        }));
                    }
                }
                Err(error) => {
                    preview.set(None);
                    let text = match failure(&error) {
                        Failure::Rejected(text) => text,
                        Failure::Conflict => CONFLICT.into(),
                        Failure::Unknown => PREVIEW_UNKNOWN.into(),
                    };
                    command.report(false, text);
                }
            }
            previewing.set(false);
        });
    });
    let state = OnlineMaterial {
        topic_id,
        command,
        preview,
        previewing,
        send,
        fetch,
        import,
        send_import,
    };
    use_context_provider(|| state);
    state
}

/// Outside the form: the result line and, while an outcome is unknown, the
/// recovery that sends the exact retained request again.
#[component]
pub(crate) fn OnlineMaterialCommands(online: OnlineMaterial) -> Element {
    let retry = online.command.retry.read().clone();
    let import = online.import.retry.read().clone();
    rsx! {
        if retry.unknown {
            Recovery { id: "online-material", wording: RECOVERY, unknown: UNKNOWN, pending: retry.pending,
                onretry: move |_| { if let Some(request) = online.command.recover() { online.send.call(request); } }
            }
        }
        OutcomeLine { id: "online-material".to_owned(), slot: online.command.outcome }
        if import.unknown {
            Recovery { id: IMPORT_SCOPE, wording: IMPORT_RECOVERY, unknown: IMPORT_UNKNOWN, pending: import.pending,
                onretry: move |_| { if let Some(request) = online.import.recover() { online.send_import.call(request); } }
            }
        }
        OutcomeLine { id: IMPORT_SCOPE.to_owned(), slot: online.import.outcome }
    }
}

impl OnlineMaterial {
    /// Whether an import is in flight or its outcome is unknown, so no
    /// other import starts.
    pub(crate) fn importing(self) -> bool {
        let retry = self.import.retry.read();
        retry.pending || retry.unknown
    }

    /// Whether an import request is in flight right now (an unknown
    /// outcome keeps the button disabled but is not a fetch in progress).
    pub(crate) fn fetching(self) -> bool {
        self.import.retry.read().pending
    }

    /// Starts importing `material_id` again, as seen at `version`; unchanged
    /// input reuses the retained command.
    pub(crate) fn import_again(self, material_id: Uuid, version: u64) {
        let mut retained = self.import.retry;
        let candidate = ImportOnlineMaterialAgainRequestWire {
            topic_id: self.topic_id,
            command_id: Uuid::nil(),
            material_id,
            expected_version: version,
        };
        let request = retained.write().submit(0, |_| candidate);
        if let Some(request) = request {
            self.send_import.call(request);
        }
    }
}

fn value(fields: &Signal<Fields>, name: &str) -> String {
    fields.read().get(name).cloned().unwrap_or_default()
}

/// The online section of the register form: source, address, preview and
/// the register buttons. Hidden while a request's outcome is unknown.
#[component]
pub(crate) fn OnlineMaterialForm() -> Element {
    let online = use_context::<OnlineMaterial>();
    let topic = online.topic_id.to_string();
    let sources = use_resource(use_reactive!(
        |topic| async move { online_sources(topic).await }
    ));
    let command = online.command;
    let mut retained = command.retry;
    let fields = command.fields;
    let mut errors = command.errors;
    let mut preview = online.preview;
    let retry = command.retry.read().clone();
    let busy = retry.pending || retry.unknown || (online.previewing)();
    // A preview belongs to the connection and address it was made for.
    let connection = value(&fields, SOURCE);
    let address = value(&fields, ADDRESS);
    use_effect(use_reactive!(|connection, address| {
        let stale = preview
            .peek()
            .as_ref()
            .is_some_and(|shown| shown.connection != connection || shown.address != address);
        if stale {
            preview.set(None);
        }
    }));
    if retry.unknown {
        return rsx! {};
    }
    let listed = match &*sources.read_unchecked() {
        None => return rsx! { p { role: "status", "Loading online sources…" } },
        Some(Err(_)) => return rsx! { p { role: "alert", "Online sources could not be loaded." } },
        Some(Ok(listed)) => listed.sources.clone(),
    };
    if listed.is_empty() {
        return rsx! { p { "{NOTICE}" } p { "{NO_SOURCES}" } };
    }
    let options: Vec<(String, String)> = listed
        .iter()
        .map(|source| {
            (
                source.connection.clone(),
                format!("{} — {}", source.label, source.boundary),
            )
        })
        .collect();
    let allowed = listed
        .iter()
        .find(|source| source.connection == connection)
        .map(|source| source.origins.join(", "));
    let shown = preview.read().clone();
    rsx! {
        p { class: "mt-3", "{NOTICE}" }
        Choice { name: SOURCE, options, fields, errors, scope: SCOPE.to_owned() }
        if let Some(allowed) = allowed { p { "Allowed addresses start with: {allowed}" } }
        TextField { name: ADDRESS, fields, errors, scope: SCOPE.to_owned() }
        TextField { name: TITLE, fields, errors, scope: SCOPE.to_owned() }
        button { r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3", disabled: busy,
            onclick: move |_| {
                let connection = value(&fields, SOURCE);
                let address = value(&fields, ADDRESS);
                errors.write().clear();
                if connection.is_empty() { errors.write().insert(SOURCE.into(), ONLINE_CHOOSE_SOURCE.into()); return; }
                if let Some(problem) = online_address_problem(&address) { errors.write().insert(ADDRESS.into(), problem.into()); return; }
                online.fetch.call((connection, address));
            },
            if (online.previewing)() { "Fetching…" } else { "Preview online material" }
        }
        if let Some(shown) = shown {
            section { "data-component": "online-preview", class: "mt-3",
                h4 { class: "font-semibold", "Preview" }
                match shown.result.clone() {
                    OnlineMaterialPreviewWire::Fetched { address, final_address, source, boundary, collected_at_micros, version_kind, version, sha256, format, size_bytes, chars, body } => rsx! {
                        p { "Source: {source}" }
                        p { "Source boundary: {boundary}" }
                        p { "Address: {address}" }
                        if let Some(final_address) = final_address { p { "Fetched from: {final_address}" } }
                        p { "Collected at: {utc(collected_at_micros)}" }
                        if let Some(etag) = version { p { "Version: {version_kind} {etag}" } } else { p { "Version: {version_kind}" } }
                        p { title: "{sha256}", "SHA-256: {sha256}" }
                        p { "Format: {format} · {size_bytes} bytes · {chars} characters" }
                        p { "{STORED_NOTE}" }
                        pre { class: "whitespace-pre-wrap", "{body}" }
                        button { r#type: "button", class: "mt-3 rounded bg-accent-primary px-4 py-3 text-on-accent", disabled: busy,
                            onclick: move |_| {
                                if let Some(problem) = online_title_problem(&value(&fields, TITLE)) { errors.write().insert(TITLE.into(), problem.into()); return; }
                                let candidate = OnlineMaterialRegisterWire {
                                    topic_id: online.topic_id,
                                    command_id: Uuid::nil(),
                                    connection: shown.connection.clone(),
                                    address: shown.address.clone(),
                                    title: value(&fields, TITLE),
                                    expectation: OnlineExpectationWire::Fetched { sha256: sha256.clone() },
                                };
                                let request = retained.write().submit(0, |_| candidate);
                                if let Some(request) = request { online.send.call(request); }
                            },
                            "Register online material"
                        }
                    },
                    OnlineMaterialPreviewWire::Unconfirmed { address, source, boundary, collected_at_micros, reason } => rsx! {
                        p { "Source: {source}" }
                        p { "Source boundary: {boundary}" }
                        p { "Address: {address}" }
                        p { "Collected at: {utc(collected_at_micros)}" }
                        p { "Could not fetch: {reason}." }
                        p { "{UNCONFIRMED_NOTE}" }
                        button { r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3", disabled: busy,
                            onclick: move |_| {
                                if let Some(problem) = online_title_problem(&value(&fields, TITLE)) { errors.write().insert(TITLE.into(), problem.into()); return; }
                                let candidate = OnlineMaterialRegisterWire {
                                    topic_id: online.topic_id,
                                    command_id: Uuid::nil(),
                                    connection: shown.connection.clone(),
                                    address: shown.address.clone(),
                                    title: value(&fields, TITLE),
                                    expectation: OnlineExpectationWire::Unconfirmed,
                                };
                                let request = retained.write().submit(0, |_| candidate);
                                if let Some(request) = request { online.send.call(request); }
                            },
                            "Register as unconfirmed"
                        }
                    },
                }
            }
        }
        FieldError { name: SOURCE, errors, scope: SCOPE.to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_retained_request_keeps_its_command_id_until_the_input_changes() {
        let request = |title: &str| OnlineMaterialRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            connection: "fake-docs".into(),
            address: "http://a.test/x.md".into(),
            title: title.into(),
            expectation: OnlineExpectationWire::Fetched {
                sha256: "0".repeat(64),
            },
        };
        let mut retry = crate::command::Retry::<OnlineMaterialRegisterWire>::new();
        let first = retry.submit(0, |_| request("Doc")).unwrap();
        retry.failed(&Failure::Unknown);
        // Unknown outcome: only the recovery sends, with the exact request.
        assert_eq!(retry.submit(0, |_| request("Doc")), None);
        assert_eq!(retry.recover(), Some(first.clone()));
        // A confirmed refusal frees the identity for a changed request.
        retry.failed(&Failure::Rejected("no".into()));
        retry.request = None;
        let second = retry.submit(0, |_| request("Doc")).unwrap();
        assert_ne!(second.command_id, first.command_id);
        retry.failed(&Failure::Rejected("no".into()));
        // Unchanged input reuses the retained command; a change starts a new one.
        let same = retry.submit(0, |_| request("Doc")).unwrap();
        assert_eq!(same.command_id, second.command_id);
        retry.failed(&Failure::Rejected("no".into()));
        assert_ne!(
            retry.submit(0, |_| request("Other")).unwrap().command_id,
            second.command_id
        );
    }

    #[test]
    fn a_late_preview_for_changed_fields_is_not_published() {
        assert!(preview_is_current(
            ("c", "http://a.test/x"),
            ("c", "http://a.test/x")
        ));
        assert!(!preview_is_current(
            ("c", "http://a.test/x"),
            ("c", "http://a.test/y")
        ));
        assert!(!preview_is_current(
            ("c", "http://a.test/x"),
            ("d", "http://a.test/x")
        ));
        assert!(!preview_is_current(("c", "http://a.test/x"), ("", "")));
    }

    #[test]
    fn only_a_definitive_refusal_of_the_request_resets_its_identity() {
        assert!(resets_identity(&Failure::Rejected(ONLINE_CHANGED.into())));
        assert!(resets_identity(&Failure::Rejected(
            ONLINE_ADDRESS_NOT_ALLOWED.into()
        )));
        // `not found` (a replay after membership ended) is unresolved.
        assert!(!resets_identity(&Failure::Rejected(UNAVAILABLE.into())));
        assert!(!resets_identity(&Failure::Unknown));
        assert!(!resets_identity(&Failure::Conflict));
        // The server's `not found` is what maps to the unavailable sentence.
        let error = ServerFnError::new("not found");
        assert_eq!(failure(&error), Failure::Rejected(UNAVAILABLE.into()));
    }

    #[test]
    fn only_a_conflict_resets_the_identity_on_reload() {
        let request = OnlineMaterialRegisterWire {
            topic_id: Uuid::from_u128(1),
            command_id: Uuid::nil(),
            connection: "c".into(),
            address: "http://a.test/".into(),
            title: "T".into(),
            expectation: OnlineExpectationWire::Unconfirmed,
        };
        let mut retry = crate::command::Retry::<OnlineMaterialRegisterWire>::new();
        let sent = retry.submit(0, |_| request.clone()).unwrap();
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        assert_eq!(
            retry.recover(),
            Some(sent.clone()),
            "a reload keeps an unknown request"
        );
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert!(retry.request.is_none());
    }
}
