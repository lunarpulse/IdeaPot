//! Non-display server comparisons, field keys, wire tokens and DOM selectors.

/// The claim and objection states the screens compare against.
pub(crate) const IF_PREMISE: &str = "If premise";

/// The server's tokens of a claim's verification state and contribution form
/// (request values: they are never translated, the forms show catalog labels).
pub(crate) const VERIFIED_FACT: &str = "Verified fact";

pub(crate) const CONDITIONAL_ASSUMPTION: &str = "Conditional assumption";

pub(crate) const UNCERTAINTY: &str = "Uncertainty";

pub(crate) const FORM_CLAIM: &str = "Claim";

pub(crate) const FORM_OPINION: &str = "Opinion";

pub(crate) const FORM_INSIGHT: &str = "Insight";

/// The field names `workbench::field_key` ties the claim rules to.
pub(crate) const CLAIM_BODY: &str = "Claim body";

pub(crate) const CONTRIBUTION_FORM: &str = "Contribution form";

pub(crate) const VERIFICATION_STATE: &str = "Verification state";

pub(crate) const CONFIRMATION_CONDITION: &str = "Confirmation condition";

pub(crate) const REVIEW_RESULT: &str = "Review result";

pub(crate) const READABLE_EVIDENCE: &str = "Readable evidence";

/// The field names of the other S-02 forms, and the tokens their choices send.
pub(crate) const PURPOSE: &str = "Purpose";

pub(crate) const CHANGE_REASON: &str = "Change reason";

pub(crate) const STATEMENT: &str = "Statement";

pub(crate) const SOURCE: &str = "Source";

pub(crate) const APPLICABILITY: &str = "Applicability";

pub(crate) const REASON: &str = "Reason";

pub(crate) const KNOWN_REASON: &str = "Known reason";

pub(crate) const RESOLUTION: &str = "Resolution";

pub(crate) const TARGET_CITED_EVIDENCE: &str = "Target cited evidence";

pub(crate) const RELATION_KIND: &str = "Relation kind";

/// The field names of the S-07 and S-08 forms (`workbench::field_key` ties the
/// services' sentences to them) and the tokens their choices send.
pub(crate) const KEY_QUESTION: &str = "Key question";

/// The key the reason of an understanding check, a stance and a statement is
/// tied to (one sentence, three forms; the control's label is the catalog's).
pub(crate) const ALIGNMENT_REASON: &str = "Alignment reason";

pub(crate) const STANCE_POSITION: &str = "Position";

pub(crate) const VISIBILITY: &str = "Visibility";

pub(crate) const STATEMENT_POSITION: &str = "Statement on this decision";

pub(crate) const REASON_VISIBILITY: &str = "Reason visibility";

pub(crate) const DECISION_WORDING: &str = "Decision wording";

pub(crate) const REVISION_REASON: &str = "Reason for revision";

pub(crate) const PREMISES: &str = "Premises";

pub(crate) const STANCE_SUPPORT: &str = "Support";

pub(crate) const STANCE_OPPOSE: &str = "Oppose";

pub(crate) const STANCE_UNDECIDED: &str = "Undecided";

pub(crate) const STANCE_ONLY_ME: &str = "Holder";

pub(crate) const STANCE_TOPIC_MEMBERS: &str = "TopicMembers";

pub(crate) const STATEMENT_AGREE: &str = "Agree";

pub(crate) const STATEMENT_DISSENT: &str = "Dissent";

pub(crate) const STATEMENT_HOLD: &str = "Hold";

pub(crate) const REASON_ONLY_ME: &str = "Holder";

pub(crate) const REASON_RELATED_MEMBERS: &str = "RelatedMembers";

/// The server's outcome of an understanding check, and of the consensus.
pub(crate) const OUTCOME_ALIGNED: &str = "Aligned";

pub(crate) const OUTCOME_CONSENSUS: &str = "Consensus";

/// The kinds of cause a change of the context names.
pub(crate) const CAUSE_MATERIAL_WITHDRAWN: &str = "MaterialWithdrawn";

pub(crate) const CAUSE_MATERIAL_ACCESS_LOST: &str = "MaterialAccessLost";

/// Why the consensus does not allow a preview (`ConsensusWire::block_reason`).
pub(crate) const BLOCK_NO_DECISION: &str = "NoDecision";

pub(crate) const BLOCK_TOO_FEW: &str = "TooFewRelatedMembers";

pub(crate) const BLOCK_NOT_CURRENT: &str = "StatementsNotCurrent";

pub(crate) const BLOCK_AGREEMENT_MISSING: &str = "AgreementMissing";

pub(crate) const TO_CLAIM: &str = "To claim";

pub(crate) const RELATION_DEPENDS_ON: &str = "Depends on";

pub(crate) const RELATION_DISPUTES: &str = "Disputes";

pub(crate) const RESOLUTION_ACCEPTED: &str = "Accepted";

pub(crate) const RESOLUTION_UNRESOLVED: &str = "Unresolved";

pub(crate) const RESOLUTION_REJECTED: &str = "Rejected";

/// An objection that cites no evidence of the claim.
pub(crate) const CLAIM_ONLY: &str = "claim-only";

pub(crate) const OBJECTION_REVIEWING: &str = "Reviewing";

pub(crate) const OBJECTION_UNRESOLVED: &str = "Unresolved";

/// The server's tokens of a material (`MaterialWire::channel`, `audience`,
/// `extraction`) and of the sharing default's source. The screens show catalog
/// names for them; the tokens themselves are what the server says and takes.
pub(crate) const CHANNEL_MARKDOWN: &str = "Markdown";

pub(crate) const CHANNEL_PDF: &str = "PDF";

pub(crate) const CHANNEL_DOCX: &str = "DOCX";

pub(crate) const CHANNEL_IMAGE: &str = "Image";

pub(crate) const CHANNEL_OFFLINE: &str = "Offline record";

pub(crate) const CHANNEL_ONLINE: &str = "Online material";

pub(crate) const CHANNEL_GIT: &str = "Git document";

pub(crate) const CHANNEL_CONVERSATION: &str = "Slack conversation";

pub(crate) const AUDIENCE_TOPIC_MEMBERS: &str = "Topic members";

pub(crate) const AUDIENCE_ONLY_ME: &str = "Only me";

/// How the server decorates an `Only me` audience for the registrant who
/// shared it (followed by the recipients' names) and for a recipient (followed
/// by the registrant's). The names are never drawn from them.
pub(crate) const AUDIENCE_SHARED_PREFIX: &str = "Only me · shared with ";

pub(crate) const AUDIENCE_SHARED_WITH_YOU_PREFIX: &str = "Shared with you by ";

/// `MaterialWire::extraction` of a clean, citable extraction, and of one that
/// stayed unconfirmed.
pub(crate) const EXTRACTED: &str = "Extracted";

pub(crate) const UNCONFIRMED_EXTRACTION: &str = "Extraction unconfirmed";

pub(crate) const SOURCE_TOPIC_DEFAULT: &str = "Topic default";

pub(crate) const SOURCE_WORKSPACE_DEFAULT: &str = "Workspace default";

/// The field names `workbench::field_key` ties the material rules to.
pub(crate) const MATERIAL_TITLE: &str = "Material title";

pub(crate) const AUDIENCE: &str = "Audience";

pub(crate) const MATERIAL_FILE: &str = "Material file";

pub(crate) const MARKDOWN_FILE: &str = "Markdown file";

pub(crate) const VERSION_REASON: &str = "Reason for new version";

/// The image interpretation controls; only an image form renders them.
pub(crate) const INTERPRETATION: &str = "Interpretation";

pub(crate) const POSITION: &str = "Position in image";

/// The registration choice between a file, an offline record and an online
/// material, and its options.
pub(crate) const MATERIAL_INPUT: &str = "Material input";

pub(crate) const FILE_INPUT: &str = "File";

pub(crate) const OFFLINE_INPUT: &str = "Offline record";

pub(crate) const ONLINE_INPUT: &str = "Online material";

pub(crate) const GIT_INPUT: &str = "Git document";

pub(crate) const CONVERSATION_INPUT: &str = "Slack conversation";

/// What a preview of a direct or group direct message says it could not
/// fetch: the one failure that cannot be registered as unconfirmed.
pub(crate) const CONVERSATION_DIRECT_REASON: &str = "The conversation is a direct message";

/// The boundary an unconfirmed conversation is recorded with: the channel
/// could not be observed, so it is assumed private.
pub(crate) const CONVERSATION_ASSUMED_BOUNDARY: &str = "Private channel";

/// The offline record controls; only an offline registration renders them.
pub(crate) const OFFLINE_KIND: &str = "Offline record kind";

pub(crate) const PARTICIPATION_CONTEXT: &str = "Participation context";

pub(crate) const DIRECT_QUOTE: &str = "Direct quote";

pub(crate) const RECORDER_INTERPRETATION: &str = "Recorder interpretation";

pub(crate) const MISSING_REASON: &str = "Reason no record exists";

/// The kinds of offline record, as the wire names them.
pub(crate) const OFFLINE_KIND_RECORD: &str = "Record";

pub(crate) const OFFLINE_KIND_EXPLANATION: &str = "Explanation";

pub(crate) const OFFLINE_KIND_MISSING: &str = "Missing";

/// The kind labels a material read names (`OfflineMaterialWire::kind`).
pub(crate) const OFFLINE_LABEL_RECORD: &str = "Direct record";

pub(crate) const OFFLINE_LABEL_EXPLANATION: &str = "Recorder explanation";

/// The field-error key of the cited client statements.
pub(crate) const CLIENT_STATEMENTS: &str = "Client statements";

/// The field names `workbench::field_key` ties the concept, relation and link
/// rules to (the controls' labels are the catalog's, the same English words).
pub(crate) const CONCEPT_TERM: &str = "Term";

pub(crate) const CONCEPT_MEANING: &str = "Meaning";

pub(crate) const CONCEPT_REASON: &str = "Correction reason";

pub(crate) const CONCEPT_SOURCES: &str = "Sources";

pub(crate) const CONCEPT_FROM: &str = "From meaning";

pub(crate) const CONCEPT_RELATION_TYPE: &str = "Relation type";

pub(crate) const CONCEPT_TO: &str = "To meaning";

pub(crate) const CONCEPT_CONDITION: &str = "Condition (optional)";

pub(crate) const CONCEPT_LINKED_TARGET: &str = "Linked target";

/// The change reason of a relation or link. Its label says `Change reason`,
/// but the table already ties that name to the S-02 purpose and invariant
/// forms, so the relation and link rules have a name of their own: the S-02
/// forms never show an S-06 sentence and these forms never show an S-02 one.
pub(crate) const CONCEPT_CHANGE_REASON: &str = "Change reason of a relation or link";

/// The kinds of shared content the server names (`SharingContentWire::kind`).
pub(crate) const SHARING_KIND_SUMMARY: &str = "AI summary";

pub(crate) const SHARING_KIND_QA: &str = "Q&A";

pub(crate) const SHARING_KIND_INSIGHT: &str = "Insight";

pub(crate) const SHARING_KIND_MATERIAL: &str = "Material";

/// The field names `workbench::field_key` ties the sharing default's refusal
/// to (none of them is another form's name).
pub(crate) const SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD: &str = "Workspace audience";

pub(crate) const SHARING_POLICY_TOPIC_AUDIENCE_FIELD: &str = "Topic audience";

/// The server's scope tokens of a sharing default save.
pub(crate) const SHARING_POLICY_SCOPE_WORKSPACE: &str = "Workspace";

pub(crate) const SHARING_POLICY_SCOPE_TOPIC: &str = "Topic";

/// The field names `workbench::field_key` ties the execution rules to (the
/// controls' labels are the catalog's). The reason of a judgment and its
/// radio group have names of their own, so a sentence about another form's
/// reason or judgment is never tied to them.
pub(crate) const EXECUTION_NAME: &str = "Execution name";

pub(crate) const EXECUTION_DESCRIPTION: &str = "Description";

pub(crate) const EXECUTION_ASSIGNEE: &str = "Assignee";

pub(crate) const EXECUTION_REVERSIBILITY: &str = "Reversibility";

pub(crate) const EXECUTION_PROGRESS_NOTE: &str = "Progress note";

pub(crate) const EXECUTION_COMPLETION_NOTE: &str = "Completion note";

pub(crate) const EXECUTION_JUDGMENT: &str = "Judgment";

pub(crate) const EXECUTION_REASON: &str = "Reason for an execution judgment";

pub(crate) const EXECUTION_CONDITIONS: &str = "Risk and conditions";

pub(crate) const EXECUTION_REVIEW_CONDITION: &str = "Review condition";

/// The field names `workbench::field_key` ties the objection rules to (the
/// controls' labels are the catalog's, the same English words). The radio
/// group of a judgment has a name of its own, so a sentence about another
/// form's judgment is never tied to it.
pub(crate) const SCOPE_OBJECTION_IMPACT: &str = "How the decision affects you";

pub(crate) const SCOPE_OBJECTION_REASON: &str = "Why you should take part";

pub(crate) const SCOPE_OBJECTION_JUDGMENT: &str = "Judgment on a participation objection";

pub(crate) const SCOPE_OBJECTION_JUDGE_REASON: &str = "Reason for your judgment";

/// The field name `workbench::field_key` ties the generation's kind rules to
/// (a key, never drawn: the control's label is the catalog's).
pub(crate) const ARTIFACTS_DRAFT_KIND: &str = "Draft kind";

/// The field names `workbench::field_key` ties the handoff rules to (keys,
/// never drawn: each control's label is the catalog's). The purpose's key is
/// its own, so the topic purpose form never takes a handoff refusal.
pub(crate) const ARTIFACTS_HANDOFF_TARGET_FIELD: &str = "External target";

pub(crate) const ARTIFACTS_HANDOFF_PURPOSE_FIELD: &str = "Handoff purpose";

pub(crate) const ARTIFACTS_HANDOFF_ITEMS_FIELD: &str = "Handoff items";

pub(crate) const ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD: &str = "Delivered on";

pub(crate) const ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD: &str = "Delivery confirmation";

/// The field names `workbench::field_key` ties the S-11 forms' refusals to
/// (none of them is an S-02 or S-06 form's name).
pub(crate) const CLIENT_RELAY_QUESTION_FIELD: &str = "Question for the client";

pub(crate) const CLIENT_RELAY_QUOTE_FIELD: &str = "Client's words (verbatim)";

pub(crate) const CLIENT_RELAY_SPEAKER_FIELD: &str = "Who said it (client side)";

pub(crate) const CLIENT_RELAY_CHANNEL_FIELD: &str = "Channel";

pub(crate) const CLIENT_RELAY_SAID_ON_FIELD: &str = "Said on (UTC date)";

pub(crate) const CLIENT_RELAY_CHANGES_FIELD: &str = "What the client's words change";

pub(crate) const CLIENT_RELAY_CORRECTION_REASON_FIELD: &str = "Reason for the correction";

pub(crate) const CLIENT_RELAY_RELAYED_ON_FIELD: &str = "Relayed on (UTC date)";

pub(crate) const CLIENT_RELAY_NO_RESPONSE_REASON_FIELD: &str = "Reason for recording no response";

pub(crate) const CLIENT_RELAY_CHECKED_ON_FIELD: &str = "Checked on (UTC date)";

pub(crate) const CLIENT_RELAY_OUTCOME_FIELD: &str = "Client's response";

pub(crate) const CLIENT_RELAY_CONDITIONS_FIELD: &str = "Conditions the client stated";

pub(crate) const CLIENT_RELAY_EVIDENCE_FIELD: &str = "Evidence material (optional)";

/// The relation to the current response: no server sentence names it (its
/// label names the response the draft was started against).
pub(crate) const CLIENT_RELAY_RELATION_FIELD: &str =
    "How this response relates to the current response";

pub(crate) const CLIENT_RELAY_REVIEW_REASON_FIELD: &str = "Why the record is corrected";

pub(crate) const CLIENT_RELAY_REVIEW_CHANGES_FIELD: &str = "What the client's response changes";

pub(crate) const RECONSIDERATION_REASON: &str = "Why no change is needed";

pub(crate) const IMAGE_REGION_PREFIX: &str = "[region: ";
pub(crate) const OFFLINE_QUOTE_MARKER: &str = "[quote]";
pub(crate) const OFFLINE_INTERPRETATION_MARKER: &str = "[interpretation]";
pub(crate) const OFFLINE_MISSING_MARKER: &str = "[missing record]";
#[cfg(feature = "web")]
pub(crate) const HIDDEN_SELECTOR: &str = "[hidden]";
#[cfg(feature = "web")]
pub(crate) const HTTP_POST: &str = "POST";

#[cfg(feature = "web")]
pub(crate) const DOM_BODY_TAG: &str = "BODY";
pub(crate) const ARTIFACT_PRD: &str = "PRD";

macro_rules! JS_SCROLL_INTO_VIEW_SCRIPT {
    () => {
        "let tries = 0; let revealed = false; const timer = setInterval(() => {{ const section = document.getElementById('{id}'); if (section && section.closest('[hidden]')) {{ if (section.closest('[data-work-mode-hidden]')) {{ clearInterval(timer); return; }} if (!revealed) {{ revealed = true; document.getElementById('view-exploration')?.click(); }} if (++tries > 40) {{ clearInterval(timer); }} }} else if (section) {{ section.scrollIntoView(); clearInterval(timer); }} else if (++tries > 40) {{ clearInterval(timer); }} }}, 50);"
    };
}
pub(crate) use JS_SCROLL_INTO_VIEW_SCRIPT;

macro_rules! JS_FOCUS_FIRST_FIELD_SCRIPT {
    () => {
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ const container = document.getElementById('{container_id}'); if (!container) return; const usable = control => !control.matches(':disabled') && !control.closest('[hidden]') && (control.checkVisibility ? control.checkVisibility({{ visibilityProperty: true }}) : control.getClientRects().length > 0); const radios = name => [...container.querySelectorAll('input[type=radio]:not([disabled])')].filter(radio => radio.name === name && usable(radio)); for (const control of container.querySelectorAll('textarea, input, select')) {{ if (!usable(control)) continue; if (control.type === 'radio') {{ const group = radios(control.name); const chosen = group.find(radio => radio.checked); if ((chosen ?? group[0]) !== control) continue; }} control.focus(); if (document.activeElement === control) return; }} }}));"
    };
}
pub(crate) use JS_FOCUS_FIRST_FIELD_SCRIPT;

macro_rules! JS_FOCUS_FIELD_SCRIPT {
    () => {
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ const field = document.getElementById('{id}'); const target = field && (field.matches('input, select, textarea') ? field : (field.querySelector('input:not([disabled])') ?? field)); target?.focus(); }}));"
    };
}
pub(crate) use JS_FOCUS_FIELD_SCRIPT;

macro_rules! JS_FOCUS_WHEN_SHOWN_SCRIPT {
    () => {
        "const scopes = (window.__ideapotFocusScopes ??= {{}}); const epoch = (scopes['{scope}'] ??= 0); const handoff = (window.__ideapotFocusHandoff ?? 0); requestAnimationFrame(() => requestAnimationFrame(() => {{ if (scopes['{scope}'] !== epoch) {{ dioxus.send(false); return; }} if ((window.__ideapotFocusHandoff ?? 0) !== handoff) {{ dioxus.send(true); return; }} const element = document.getElementById('{id}'); if (!element || element.closest('[hidden]')) {{ dioxus.send(false); return; }} const editing = document.activeElement; if (editing && editing !== element && editing.matches('textarea, select, input:not([type=button]):not([type=submit]):not([type=reset]):not([type=checkbox]):not([type=radio]):not([type=file])') && !editing.closest('[hidden]')) {{ dioxus.send(true); return; }} for (let d = element.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true; element.focus(); dioxus.send(document.activeElement === element); }}));"
    };
}
pub(crate) use JS_FOCUS_WHEN_SHOWN_SCRIPT;

macro_rules! JS_FOCUS_ELEMENT_SCRIPT {
    () => {
        "const handoff = (window.__ideapotFocusHandoff ?? 0); if (window.__ideapotActions === undefined) {{ window.__ideapotActions = 0; const act = () => {{ window.__ideapotActions += 1; }}; document.addEventListener('pointerdown', act, true); document.addEventListener('input', act, true); document.addEventListener('click', act, true); document.addEventListener('keydown', event => {{ if (!event.repeat) act(); }}, true); }} const actions = window.__ideapotActions; requestAnimationFrame(() => requestAnimationFrame(() => {{ if ((window.__ideapotFocusHandoff ?? 0) !== handoff) return; if (window.__ideapotActions !== actions) return; document.getElementById('{id}')?.focus(); }}));"
    };
}
pub(crate) use JS_FOCUS_ELEMENT_SCRIPT;

macro_rules! JS_FOCUS_ELEMENT_IN_VIEW_SCRIPT {
    () => {
        "window.__ideapotFocusHandoff = (window.__ideapotFocusHandoff ?? 0) + 1; requestAnimationFrame(() => requestAnimationFrame(() => {{ const el = document.getElementById('{id}'); if (el) {{ el.focus(); el.scrollIntoView({{ block: 'nearest', inline: 'nearest' }}); }} }}));"
    };
}
pub(crate) use JS_FOCUS_ELEMENT_IN_VIEW_SCRIPT;

macro_rules! JS_CANCEL_FOCUS_SCRIPT {
    () => {
        "delete window.__ideapotFocusScopes?.['{scope}'];"
    };
}
pub(crate) use JS_CANCEL_FOCUS_SCRIPT;

macro_rules! JS_FOCUS_FIRST_PRESENT_SCRIPT {
    () => {
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ for (const id of [{list}]) {{ const element = document.getElementById(id); if (element && !element.closest('[hidden]')) {{ element.focus(); if (document.activeElement === element) return; }} }} }}));"
    };
}
pub(crate) use JS_FOCUS_FIRST_PRESENT_SCRIPT;

macro_rules! JS_REMEMBER_WORK_MODE_SCRIPT {
    () => {
        "document.cookie = '{}=' + '{}' + '; Path=/; Max-Age=31536000; SameSite=Lax' + (location.protocol === 'https:' ? '; Secure' : '');"
    };
}
pub(crate) use JS_REMEMBER_WORK_MODE_SCRIPT;

pub(crate) const JS_LOCATION_HASH_SCRIPT: &str = "const id = decodeURIComponent(location.hash.slice(1)); if (id) { let tries = 0; let revealed = false; const timer = setInterval(() => { const target = document.getElementById(id); if (target && target.closest('[hidden]')) { if (target.closest('[data-work-mode-hidden]')) { clearInterval(timer); return; } if (!revealed) { revealed = true; document.getElementById('view-exploration')?.click(); } if (++tries > 40) { clearInterval(timer); } } else if (target) { target.scrollIntoView(); clearInterval(timer); } else if (++tries > 40) { clearInterval(timer); } }, 50); }";

pub(crate) const JS_REVEAL_SCRIPT: &str = "window.__ipReveal = (explicit) => { const id = explicit || decodeURIComponent(location.hash.slice(1)); if (!(id.startsWith('claim-') || id.startsWith('objection-'))) return; const details = document.getElementById('relied-evidence'); if (!details) return; if (details.closest('[hidden]')) { if (details.closest('[data-work-mode-hidden]')) return; document.getElementById('view-exploration')?.click(); } details.open = true; let tries = 0; const timer = setInterval(() => { const target = document.getElementById(id); if (target) { for (let d = target.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true; } if (target && target.getClientRects().length > 0) { target.scrollIntoView(); clearInterval(timer); } else if (++tries > 40) { clearInterval(timer); } }, 50); }; if (!window.__ipRevealBound) { window.__ipRevealBound = true; window.addEventListener('hashchange', () => window.__ipReveal && window.__ipReveal()); } window.__ipReveal();";

pub(crate) const ACCEPT_IMAGE: &str = ".png,.jpg,.jpeg,.webp";

/// The files a corrected offline record may carry: any original (a scan or photo).
pub(crate) const ACCEPT_ORIGINALS: &str = ".pdf,.docx,.png,.jpg,.jpeg,.webp";
pub(crate) const REGISTRATION_ACCEPT: &str = ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp";

/// The automation limit's DOM tokens: whether the deployment value is set
/// (`data-limit`), and the S-03 automatic progress states
/// (`data-automatic-progress`).
pub(crate) const AUTOMATION_LIMIT_SET: &str = "set";
pub(crate) const AUTOMATION_LIMIT_UNSET: &str = "unset";
pub(crate) const AUTOMATIC_PROGRESS_BEFORE_START: &str = "before_start";
pub(crate) const AUTOMATIC_PROGRESS_IN_PROGRESS: &str = "in_progress";
pub(crate) const AUTOMATIC_PROGRESS_EXHAUSTED: &str = "exhausted";
/// The settings screen's automation limit panel heading, the anchor S-03's
/// settings path names.
pub(crate) const AUTOMATION_PANEL_HEADING_ANCHOR: &str = "settings-automation-heading";

/// The provider and purpose every model call of this deployment is approved
/// for (the application's `MODEL_PROVIDER` and `MODEL_PURPOSE`; a server test
/// keeps them equal), and the tokens of S-12's data-processing panel: what the
/// server answers a change that is out of date, and the `data-state` of a key.
pub(crate) const DATA_APPROVAL_PROVIDER: &str = "openai";
pub(crate) const DATA_APPROVAL_PURPOSE: &str = "demo";
pub(crate) const DATA_APPROVAL_IN_FORCE: &str = "in_force";
pub(crate) const DATA_APPROVAL_WITHDRAWN: &str = "withdrawn";
