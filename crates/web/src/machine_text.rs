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

/// The field names `SERVER_FIELD_ERRORS` ties the claim rules to.
pub(crate) const CLAIM_BODY: &str = "Claim body";

pub(crate) const CONTRIBUTION_FORM: &str = "Contribution form";

pub(crate) const VERIFICATION_STATE: &str = "Verification state";

pub(crate) const CONFIRMATION_CONDITION: &str = "Confirmation condition";

pub(crate) const REVIEW_RESULT: &str = "Review result";

pub(crate) const READABLE_EVIDENCE: &str = "Readable evidence";

/// The field names of the other S-02 forms, and the tokens their choices send.
pub(crate) const PURPOSE: &str = "Purpose";

pub(crate) const CHANGE_REASON: &str = "Change reason";

/// The server's refusals of a product owner change, in its words (tied to the
/// profile form's owner field by [`crate::topic_forms::ProfileSpec`]).
pub(crate) const PROFILE_OWNER_NOT_MEMBER: &str =
    "The product owner must be a current topic member";

pub(crate) const PROFILE_OWNER_NOT_ALLOWED: &str =
    "Only the current product owner can reassign the product owner";

pub(crate) const STATEMENT: &str = "Statement";

pub(crate) const SOURCE: &str = "Source";

pub(crate) const APPLICABILITY: &str = "Applicability";

pub(crate) const REASON: &str = "Reason";

pub(crate) const KNOWN_REASON: &str = "Known reason";

pub(crate) const RESOLUTION: &str = "Resolution";

pub(crate) const TARGET_CITED_EVIDENCE: &str = "Target cited evidence";

pub(crate) const RELATION_KIND: &str = "Relation kind";

/// The field names of the S-07 and S-08 forms (`SERVER_FIELD_ERRORS` ties the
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

/// The sentences the officialization refuses with that the screen tells as
/// they are.
pub(crate) const OFFICIALIZE_NEEDS_AGREEMENT: &str = "Officializing requires explicit agreement from every related member on the current wording at the current topic version.";

pub(crate) const OFFICIALIZE_ALREADY: &str =
    "This wording is already official at the current topic version.";

pub(crate) const OFFICIALIZE_ONLY_RELATED: &str =
    "Only related members can officialize this decision.";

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

/// What a refusal says when the stored original is gone and has to be uploaded again.
pub(crate) const UPLOAD_AGAIN: &str = "upload the file again";

/// The field names `SERVER_FIELD_ERRORS` ties the material rules to.
pub(crate) const MATERIAL_TITLE: &str = "Material title";

pub(crate) const AUDIENCE: &str = "Audience";

pub(crate) const MATERIAL_FILE: &str = "Material file";

pub(crate) const MARKDOWN_FILE: &str = "Markdown file";

pub(crate) const VERSION_REASON: &str = "Reason for new version";

/// The image interpretation controls; only an image form renders them.
pub(crate) const INTERPRETATION: &str = "Interpretation";

pub(crate) const POSITION: &str = "Position in image";

/// Mirrors the server's message for a missing or blank interpretation or position.
pub(crate) const INTERPRETATION_REQUIRED: &str =
    "Enter the interpretation and its position in the image";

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

/// Mirror the server's messages for a missing kind or a blank required field.
pub(crate) const KIND_REQUIRED: &str = "Choose the kind of offline record";

pub(crate) const CONTEXT_REQUIRED: &str = "Enter who took part and in which role";

pub(crate) const QUOTE_REQUIRED: &str = "Enter the direct quote of the record";

pub(crate) const RECORDER_INTERPRETATION_REQUIRED: &str = "Enter the recorder's interpretation";

pub(crate) const MISSING_REASON_REQUIRED: &str = "Enter why no record exists";

/// The field-error key of the cited client statements.
pub(crate) const CLIENT_STATEMENTS: &str = "Client statements";

pub(crate) const TOO_MANY_STATEMENTS: &str = "Cite at most 8 client statements.";

pub(crate) const SERVER_FIELD_ERRORS: &[(&str, &str)] = &[
    ("Purpose is required", "Purpose"),
    ("A change reason is required", "Change reason"),
    ("A reason is required", "Reason"),
    ("Invariant statement is required", "Statement"),
    ("Invariant source is required", "Source"),
    ("Invariant applicability is required", "Applicability"),
    ("Choose a .md file", "Markdown file"),
    (
        "Choose a .md, .pdf, .docx, .png, .jpg or .webp file",
        "Material file",
    ),
    (
        "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original",
        "Material file",
    ),
    ("Choose a .pdf file", "Material file"),
    ("Choose a .docx file", "Material file"),
    ("Choose a .png, .jpg or .webp file", "Material file"),
    (
        "Upload the PDF original before registering",
        "Material file",
    ),
    (
        "Upload the DOCX original before registering",
        "Material file",
    ),
    (
        "Upload the image original before registering",
        "Material file",
    ),
    ("The file is not a PDF", "Material file"),
    ("The file is not a DOCX", "Material file"),
    ("The file is not a PNG, JPEG or WebP image", "Material file"),
    (
        "The file is not a PDF, DOCX, PNG, JPEG or WebP original",
        "Material file",
    ),
    ("The PDF exceeds the input size limit", "Material file"),
    ("The DOCX exceeds the input size limit", "Material file"),
    ("The image exceeds the input size limit", "Material file"),
    (
        "Only an image takes an interpretation and position",
        "Material file",
    ),
    (crate::machine_text::INTERPRETATION_REQUIRED, crate::machine_text::INTERPRETATION),
    ("Enter the position on one line", crate::machine_text::POSITION),
    (
        "The uploaded original is missing; upload the file again",
        "Material file",
    ),
    (
        "The uploaded original does not match its digest; upload the file again",
        "Material file",
    ),
    (
        "The uploaded original expired; upload the file again",
        "Material file",
    ),
    ("The Markdown file must not be empty", "Material file"),
    ("The Markdown file must not be empty", "Markdown file"),
    ("Material title is required", "Material title"),
    ("Choose who can access this material", "Audience"),
    (
        "Reason for new version is required",
        "Reason for new version",
    ),
    ("Claim body is required", "Claim body"),
    ("Choose a contribution form", "Contribution form"),
    ("Choose a verification state", "Verification state"),
    (
        "A confirmation condition is required for a conditional assumption",
        "Confirmation condition",
    ),
    (
        "conditional assumptions require a confirmation condition",
        "Confirmation condition",
    ),
    (
        "A review result is required for a verified fact",
        "Review result",
    ),
    ("A review result is required", "Review result"),
    ("An objection reason is required", "Reason"),
    ("Accepting an objection requires readable evidence", "Readable evidence"),
    ("Use evidence that every topic member can see to accept an objection", "Readable evidence"),
    ("Choose an objection resolution", "Resolution"),
    ("objection evidence must be cited by the target claim", "Target cited evidence"),
    ("Withdrawn or unavailable material cannot be cited as evidence", "Readable evidence"),
    (
        "A verified fact requires readable evidence",
        "Readable evidence",
    ),
    (
        "verified facts require at least one readable evidence item",
        "Readable evidence",
    ),
    (
        "Material with unconfirmed extraction cannot be cited as evidence",
        "Readable evidence",
    ),
    // The cited client statements; every such refusal names them.
    (crate::machine_text::TOO_MANY_STATEMENTS, crate::machine_text::CLIENT_STATEMENTS),
    ("Cite each client statement only once.", crate::machine_text::CLIENT_STATEMENTS),
    (
        "Choose client statements recorded in this topic's client relay.",
        crate::machine_text::CLIENT_STATEMENTS,
    ),
    ("Choose a relation kind", "Relation kind"),
    // S-07 and S-08: the sentences the services refuse with, tied to the
    // field of the form that drew it.
    ("Key question is required", crate::machine_text::KEY_QUESTION),
    ("Reason is required", crate::machine_text::ALIGNMENT_REASON),
    ("Choose a position", crate::machine_text::STANCE_POSITION),
    ("Choose a position", crate::machine_text::STATEMENT_POSITION),
    ("Choose who can see your stance", crate::machine_text::VISIBILITY),
    ("Choose who can see your reason", crate::machine_text::REASON_VISIBILITY),
    ("Decision wording is required", crate::machine_text::DECISION_WORDING),
    ("Reason for revision is required", crate::machine_text::REVISION_REASON),
    ("Only a person can link premises to a decision.", crate::machine_text::PREMISES),
    // S-06 concepts, relations and links: the concept service's sentences,
    // tied to the field of the form that drew it (a concept's creation, an
    // added meaning, a meaning's correction; a relation's or link's record,
    // correction or retraction). A reason sentence names both reasons: each
    // form takes only the one it draws.
    ("Enter the term.", crate::machine_text::CONCEPT_TERM),
    (
        "Remove control characters and line breaks from the term.",
        crate::machine_text::CONCEPT_TERM,
    ),
    (
        "Keep the term to 120 characters or fewer.",
        crate::machine_text::CONCEPT_TERM,
    ),
    ("Enter the meaning.", crate::machine_text::CONCEPT_MEANING),
    (
        "Remove control characters from the meaning.",
        crate::machine_text::CONCEPT_MEANING,
    ),
    (
        "Keep the meaning to 4000 characters or fewer.",
        crate::machine_text::CONCEPT_MEANING,
    ),
    (
        "Enter why the meaning is corrected.",
        crate::machine_text::CONCEPT_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::CONCEPT_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::CONCEPT_REASON,
    ),
    ("Enter why this is changed.", crate::machine_text::CONCEPT_CHANGE_REASON),
    (
        "Remove control characters from the reason.",
        crate::machine_text::CONCEPT_CHANGE_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::CONCEPT_CHANGE_REASON,
    ),
    ("Enter the condition.", crate::machine_text::CONCEPT_CONDITION),
    (
        "Remove control characters from the condition.",
        crate::machine_text::CONCEPT_CONDITION,
    ),
    (
        "Keep the condition to 4000 characters or fewer.",
        crate::machine_text::CONCEPT_CONDITION,
    ),
    ("Choose at most 10 sources.", crate::machine_text::CONCEPT_SOURCES),
    ("Choose each source only once.", crate::machine_text::CONCEPT_SOURCES),
    (
        ideapot_wire::concept::CONCEPT_SOURCE_UNAVAILABLE,
        crate::machine_text::CONCEPT_SOURCES,
    ),
    (
        ideapot_wire::concept::CONCEPT_TARGET_UNAVAILABLE,
        crate::machine_text::CONCEPT_LINKED_TARGET,
    ),
    (
        "A meaning cannot be related to itself.",
        crate::machine_text::CONCEPT_TO,
    ),
    // S-09 participation objections: the scope objection service's
    // sentences, tied to the field of the form that drew it (an objection;
    // a judgment of one). A reason sentence names both reasons: each form
    // takes only the one it draws.
    (
        "Describe how the decision affects you.",
        crate::machine_text::SCOPE_OBJECTION_IMPACT,
    ),
    (
        "Remove control characters from the impact.",
        crate::machine_text::SCOPE_OBJECTION_IMPACT,
    ),
    (
        "Keep the impact to 1000 characters or fewer.",
        crate::machine_text::SCOPE_OBJECTION_IMPACT,
    ),
    (
        "Explain why you should take part in the decision.",
        crate::machine_text::SCOPE_OBJECTION_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::SCOPE_OBJECTION_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::SCOPE_OBJECTION_REASON,
    ),
    (
        "Give a reason for your judgment.",
        crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
    ),
    // S-09 executions: the execution service's sentences and the domain's
    // refusals of a judgment, tied to the field of the form that drew it (a
    // registration; a progress or completion note; a judgment on an
    // execution). A note sentence names both notes and a reason sentence
    // the judgment's reason too: each form takes only the one it draws.
    ("Name the execution.", crate::machine_text::EXECUTION_NAME),
    (
        "Keep the execution name on one line.",
        crate::machine_text::EXECUTION_NAME,
    ),
    (
        "Keep the execution name to 120 characters or fewer.",
        crate::machine_text::EXECUTION_NAME,
    ),
    ("Describe the execution.", crate::machine_text::EXECUTION_DESCRIPTION),
    (
        "Remove control characters from the description.",
        crate::machine_text::EXECUTION_DESCRIPTION,
    ),
    (
        "Keep the description to 2000 characters or fewer.",
        crate::machine_text::EXECUTION_DESCRIPTION,
    ),
    (
        "Choose a related member as the assignee.",
        crate::machine_text::EXECUTION_ASSIGNEE,
    ),
    ("Write a progress note.", crate::machine_text::EXECUTION_PROGRESS_NOTE),
    ("Write a completion note.", crate::machine_text::EXECUTION_COMPLETION_NOTE),
    (
        "Remove control characters from the note.",
        crate::machine_text::EXECUTION_PROGRESS_NOTE,
    ),
    (
        "Remove control characters from the note.",
        crate::machine_text::EXECUTION_COMPLETION_NOTE,
    ),
    (
        "Keep the note to 1000 characters or fewer.",
        crate::machine_text::EXECUTION_PROGRESS_NOTE,
    ),
    (
        "Keep the note to 1000 characters or fewer.",
        crate::machine_text::EXECUTION_COMPLETION_NOTE,
    ),
    (
        "Give a reason for your judgment.",
        crate::machine_text::EXECUTION_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::EXECUTION_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::EXECUTION_REASON,
    ),
    (
        "State the risk and conditions for this judgment.",
        crate::machine_text::EXECUTION_CONDITIONS,
    ),
    (
        "Remove control characters from the risk and conditions.",
        crate::machine_text::EXECUTION_CONDITIONS,
    ),
    (
        "Keep the risk and conditions to 1000 characters or fewer.",
        crate::machine_text::EXECUTION_CONDITIONS,
    ),
    (
        "State when this judgment should be reviewed.",
        crate::machine_text::EXECUTION_REVIEW_CONDITION,
    ),
    (
        "Remove control characters from the review condition.",
        crate::machine_text::EXECUTION_REVIEW_CONDITION,
    ),
    (
        "Keep the review condition to 500 characters or fewer.",
        crate::machine_text::EXECUTION_REVIEW_CONDITION,
    ),
    (
        "A halted execution can only be stopped or resumed.",
        crate::machine_text::EXECUTION_JUDGMENT,
    ),
    (
        "A stopped execution can only be kept stopped or resumed.",
        crate::machine_text::EXECUTION_JUDGMENT,
    ),
    (
        "Only a stopped execution can be resumed.",
        crate::machine_text::EXECUTION_JUDGMENT,
    ),
    // S-08 reconsideration: the "no change needed" confirmation's reason.
    (
        "Give a reason why no change is needed.",
        crate::machine_text::RECONSIDERATION_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::RECONSIDERATION_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::RECONSIDERATION_REASON,
    ),
    (
        "an if-premise cannot become a verified fact directly",
        crate::machine_text::VERIFICATION_STATE,
    ),
    ("a claim cannot relate to itself", "To claim"),
    ("this claim relation already exists", "To claim"),
    (crate::machine_text::KIND_REQUIRED, crate::machine_text::OFFLINE_KIND),
    (crate::machine_text::CONTEXT_REQUIRED, crate::machine_text::PARTICIPATION_CONTEXT),
    (crate::machine_text::QUOTE_REQUIRED, crate::machine_text::DIRECT_QUOTE),
    (crate::machine_text::RECORDER_INTERPRETATION_REQUIRED, crate::machine_text::RECORDER_INTERPRETATION),
    (crate::machine_text::MISSING_REASON_REQUIRED, crate::machine_text::MISSING_REASON),
    // The form sends only the fields the chosen kind takes; a refused
    // combination asks for another kind.
    ("Only a missing record takes a reason", crate::machine_text::OFFLINE_KIND),
    (
        "A recorder explanation has no direct quote; choose a direct record",
        crate::machine_text::OFFLINE_KIND,
    ),
    (
        "A missing record has no quote or interpretation",
        crate::machine_text::OFFLINE_KIND,
    ),
    (
        "The participation context must not contain a [quote], [interpretation] or [missing record] line",
        crate::machine_text::PARTICIPATION_CONTEXT,
    ),
    (
        "The quote must not contain a [quote], [interpretation] or [missing record] line",
        crate::machine_text::DIRECT_QUOTE,
    ),
    (
        "The interpretation must not contain a [quote], [interpretation] or [missing record] line",
        crate::machine_text::RECORDER_INTERPRETATION,
    ),
    (
        "The reason must not contain a [quote], [interpretation] or [missing record] line",
        crate::machine_text::MISSING_REASON,
    ),
    (
        "An offline record takes no file; register the original separately",
        crate::machine_text::MATERIAL_INPUT,
    ),
    // S-10 artifacts and handoff: the generation service's kind sentences
    // and the wire's handoff and delivery sentences, tied to the field of the
    // form that draws it (the generation; the choice of a handoff; the
    // record of a delivery). The other S-10 refusals (not related, an
    // undetermined scope, review needed, an earlier version, already marked
    // or delivered, a changed export, the re-delivery branches, the export's
    // own four) name no field.
    (
        "Choose the kind of artifact to generate.",
        crate::machine_text::ARTIFACTS_DRAFT_KIND,
    ),
    (
        "Remove control characters from the artifact kind.",
        crate::machine_text::ARTIFACTS_DRAFT_KIND,
    ),
    (
        "Choose PRD, UX, Architecture, Epic or Story.",
        crate::machine_text::ARTIFACTS_DRAFT_KIND,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[0],
        crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[1],
        crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[2],
        crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[0],
        crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[1],
        crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[2],
        crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_NO_ITEMS,
        crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TOO_MANY_ITEMS,
        crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DUPLICATE_ITEM,
        crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_SELECTION_CHANGED,
        crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TOO_LARGE,
        crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_ENTER_DELIVERY_DATE,
        crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DELIVERED_IN_FUTURE,
        crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DELIVERED_BEFORE_EXPORT,
        crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_CONFIRM_FILE,
        crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD,
    ),
    // S-11 question and statement forms: the client relay service's
    // sentences, tied to the field of the form that draws it (a question;
    // an answer, an opinion, a later statement; a correction; a relay; a no
    // response). The reason sentences the correction and the no response
    // share name each form's own reason, chosen by what the form draws.
    (
        "Enter the question for the client.",
        crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
    ),
    (
        "Remove control characters from the question.",
        crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
    ),
    (
        "Keep the question to 1000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
    ),
    (
        "Enter the client's words.",
        crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
    ),
    (
        "Remove control characters from the client's words.",
        crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
    ),
    (
        "Keep the client's words to 4000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
    ),
    (
        "Nothing to correct: change the client's words, who said it, the channel or the date.",
        crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
    ),
    ("Enter who said it.", crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD),
    (
        "Remove control characters and line breaks from who said it.",
        crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD,
    ),
    (
        "Keep who said it to 120 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD,
    ),
    ("Choose the channel.", crate::machine_text::CLIENT_RELAY_CHANNEL_FIELD),
    (
        "Enter the date the client said it as YYYY-MM-DD.",
        crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
    ),
    (
        "The date the client said it cannot be later than today.",
        crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
    ),
    (
        "Mark at most 8 records the client's words change.",
        crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
    ),
    (
        "Choose what the client's words change from this topic's claims, invariants and decision.",
        crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
    ),
    (
        "Mark each claim, invariant or the decision only once.",
        crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
    ),
    (
        "Give the reason for the correction.",
        crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
    ),
    (
        "Enter the date the question was relayed as YYYY-MM-DD.",
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
    ),
    (
        "The date the question was relayed cannot be later than today.",
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
    ),
    (
        "Enter why you are recording no response.",
        crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Enter the date you checked for a response as YYYY-MM-DD.",
        crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
    ),
    (
        "The date you checked for a response cannot be earlier than the date of the latest relay.",
        crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
    ),
    (
        "The date you checked for a response cannot be later than today.",
        crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
    ),
    // S-11 result relay and client response: the relay's day; the
    // response's outcome, conditions, day, evidence, correction reason and
    // marks (its words, speaker and channel share the statements' rows).
    (
        "Enter the date the result was relayed as YYYY-MM-DD.",
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
    ),
    (
        "The date the result was relayed cannot be earlier than the day this official version was officialized.",
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
    ),
    (
        "The date the result was relayed cannot be later than today.",
        crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
    ),
    (
        "Choose the client's response.",
        crate::machine_text::CLIENT_RELAY_OUTCOME_FIELD,
    ),
    (
        "Enter the conditions the client stated.",
        crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
    ),
    (
        "Remove control characters from the conditions.",
        crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
    ),
    (
        "Keep the conditions to 2000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
    ),
    (
        "Conditions apply only to an acceptance with conditions.",
        crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
    ),
    (
        "Enter the date the client responded as YYYY-MM-DD.",
        crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
    ),
    (
        "The date the client responded cannot be earlier than the day the result was relayed.",
        crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
    ),
    (
        "Choose evidence from this topic's materials that every topic member can see.",
        crate::machine_text::CLIENT_RELAY_EVIDENCE_FIELD,
    ),
    (
        "Enter why the record is corrected.",
        crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
    ),
    (
        "Mark what the client's response changes only when the client did not accept or requested changes.",
        crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
    ),
    (
        "Mark at most 8 records the client's words change.",
        crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
    ),
    (
        "Choose what the client's words change from this topic's claims, invariants and decision.",
        crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
    ),
    (
        "Mark each claim, invariant or the decision only once.",
        crate::machine_text::CLIENT_RELAY_REVIEW_CHANGES_FIELD,
    ),
    // S-12: the sharing default's audience, on the form of each scope.
    (
        "Choose Only me or Topic members.",
        crate::machine_text::SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD,
    ),
    (
        "Choose Only me or Topic members.",
        crate::machine_text::SHARING_POLICY_TOPIC_AUDIENCE_FIELD,
    ),
];

/// Server messages naming a configured limit (`<prefix><N> characters`), linked
/// to their field whatever `N` the input budget sets. The interpretation limit
/// names the image's or the offline record's control, whichever the form renders.
pub(crate) const SERVER_LIMIT_ERRORS: &[(&str, &str)] = &[
    (
        "The interpretation exceeds ",
        crate::machine_text::INTERPRETATION,
    ),
    ("The position exceeds ", crate::machine_text::POSITION),
    (
        "The participation context exceeds ",
        crate::machine_text::PARTICIPATION_CONTEXT,
    ),
    ("The quote exceeds ", crate::machine_text::DIRECT_QUOTE),
    (
        "The interpretation exceeds ",
        crate::machine_text::RECORDER_INTERPRETATION,
    ),
    ("The reason exceeds ", crate::machine_text::MISSING_REASON),
];

/// What the server says of a topic or record the member may not know, and of
/// a service it cannot reach (request tokens: the screens never show them).
pub(crate) const NOT_FOUND: &str = "not found";

pub(crate) const SERVICE_UNAVAILABLE: &str = "unavailable";

/// What the server says of a review of key-question proposals it refuses:
/// the proposals are out of date or gone, or the state they were reviewed
/// against has moved (the screens say their own sentence for each, and
/// compare only with these).
pub(crate) const PROPOSALS_OUT_OF_DATE: &str = "These proposals are out of date";

pub(crate) const PROPOSALS_GONE: &str = "These proposals are no longer available";

pub(crate) const STATE_CONFLICT: &str = "conflicts with current state";

/// What the server says of a recipient who cannot be asked: not a related
/// member of the topic, or the requester themselves.
pub(crate) const INELIGIBLE_RECIPIENT: &str = "Choose a related topic member other than yourself";

/// What the server says of a response or a withdrawal on an exchange that
/// moved on.
pub(crate) const NO_LONGER_OPEN: &str = "This request is no longer open";

/// What the server says of the withdrawal of an answer that is not there.
pub(crate) const NO_ANSWER_TO_WITHDRAW: &str = "There is no answer to withdraw";

/// What the server says of a request for a suggestion it refuses.
pub(crate) const REQUEST_CONFLICT: &str = "request conflicts with current state";

pub(crate) const BUDGET_EXHAUSTED: &str = "question budget exhausted";

pub(crate) const REQUEST_DENIED: &str = "request denied";

pub(crate) const AI_UNAVAILABLE: &str = "AI response unavailable";

/// What the server says of a private session it cannot read or write, and of
/// a job it cannot parse (every AI job's stream turns its refusal codes back
/// into these, see `job_progress::refusal_error`).
pub(crate) const SESSION_UNAVAILABLE: &str = "session unavailable";

pub(crate) const INVALID_REQUEST: &str = "invalid request";

/// What the server says of a wording suggestion requested by a member who is
/// not related to the topic, and of one for a topic without decision wording
/// (the stream's `NotRelated` and `NoWording` codes turn back into them, see
/// `job_progress::refusal_error`).
pub(crate) const NOT_RELATED: &str = "Only related members can request an AI wording suggestion.";

pub(crate) const NO_WORDING: &str = "There is no decision wording to clarify.";

/// What the server says of an AI request that used material whose source
/// cannot be sent to the AI: nothing was sent and nothing was charged (the
/// stream's `SourceNotSent` code turns back into it, see
/// `job_progress::refusal_error`).
pub(crate) const SOURCE_NOT_SENT: &str =
    "This request used material whose source cannot be sent to the AI.";

/// What the server says of a model call that was admitted and charged and
/// then did not end in a recorded result (the stream's `CallInterrupted`,
/// `CallConflict`, `CallDenied` and `CallUnavailable` codes turn back into
/// them, see `job_progress::refusal_error`). Each is distinct from every
/// refusal that happens before a charge. An interrupted outcome retains the
/// exact command; a settled failure permits a new explicit request.
pub(crate) const MODEL_CALL_INTERRUPTED: &str = "model call interrupted";

pub(crate) const MODEL_CALL_CONFLICT: &str = "model call conflict";

pub(crate) const MODEL_CALL_DENIED: &str = "model call denied";

pub(crate) const MODEL_CALL_UNAVAILABLE: &str = "model call unavailable";

/// The catalog sentence of a charged model call that did not end in a
/// recorded result; `None` for any other sentence.
pub(crate) fn model_call_failure(sentence: &str) -> Option<crate::i18n::Msg> {
    use crate::i18n::Msg;
    match sentence {
        MODEL_CALL_INTERRUPTED => Some(Msg::ModelCallInterrupted),
        MODEL_CALL_CONFLICT => Some(Msg::ModelCallConflict),
        MODEL_CALL_DENIED => Some(Msg::ModelCallDenied),
        MODEL_CALL_UNAVAILABLE => Some(Msg::ModelCallUnavailable),
        _ => None,
    }
}

pub(crate) fn settled_model_failure(sentence: &str) -> bool {
    matches!(
        sentence,
        MODEL_CALL_CONFLICT | MODEL_CALL_DENIED | MODEL_CALL_UNAVAILABLE
    )
}

/// What the server says of a summary whose selected Q&A rests on evidence
/// that changed since it was answered (the stream's `EvidenceChanged` code
/// turns back into it, see `job_progress::refusal_error`).
pub(crate) const EVIDENCE_CHANGED: &str = "Evidence changed — regenerate before use";

/// The server message that hides the home section (no session). It stays a
/// string comparison until the home list migrates to coded refusals (see the
/// deferred-work list).
pub(crate) const UNAUTHENTICATED_MESSAGE: &str = "unauthenticated";

/// The field names `SERVER_FIELD_ERRORS` ties the concept, relation and link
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

/// The field names `SERVER_FIELD_ERRORS` ties the sharing default's refusal
/// to (none of them is another form's name).
pub(crate) const SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD: &str = "Workspace audience";

pub(crate) const SHARING_POLICY_TOPIC_AUDIENCE_FIELD: &str = "Topic audience";

/// The server's scope tokens of a sharing default save.
pub(crate) const SHARING_POLICY_SCOPE_WORKSPACE: &str = "Workspace";

pub(crate) const SHARING_POLICY_SCOPE_TOPIC: &str = "Topic";

/// The field names `SERVER_FIELD_ERRORS` ties the execution rules to (the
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

/// The field names `SERVER_FIELD_ERRORS` ties the objection rules to (the
/// controls' labels are the catalog's, the same English words). The radio
/// group of a judgment has a name of its own, so a sentence about another
/// form's judgment is never tied to it.
pub(crate) const SCOPE_OBJECTION_IMPACT: &str = "How the decision affects you";

pub(crate) const SCOPE_OBJECTION_REASON: &str = "Why you should take part";

pub(crate) const SCOPE_OBJECTION_JUDGMENT: &str = "Judgment on a participation objection";

pub(crate) const SCOPE_OBJECTION_JUDGE_REASON: &str = "Reason for your judgment";

/// The field name `SERVER_FIELD_ERRORS` ties the generation's kind rules to
/// (a key, never drawn: the control's label is the catalog's).
pub(crate) const ARTIFACTS_DRAFT_KIND: &str = "Draft kind";

/// The field names `SERVER_FIELD_ERRORS` ties the handoff rules to (keys,
/// never drawn: each control's label is the catalog's). The purpose's key is
/// its own, so the topic purpose form never takes a handoff refusal.
pub(crate) const ARTIFACTS_HANDOFF_TARGET_FIELD: &str = "External target";

pub(crate) const ARTIFACTS_HANDOFF_PURPOSE_FIELD: &str = "Handoff purpose";

pub(crate) const ARTIFACTS_HANDOFF_ITEMS_FIELD: &str = "Handoff items";

pub(crate) const ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD: &str = "Delivered on";

pub(crate) const ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD: &str = "Delivery confirmation";

/// The field names `SERVER_FIELD_ERRORS` ties the S-11 forms' refusals to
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

#[cfg(not(feature = "web"))]
pub(crate) const REFLECTION_PENDING: &str = "reflection pending";
pub(crate) const TOPIC_WORKBENCH_UNAVAILABLE: &str = "Topic workbench unavailable";
pub(crate) const SHARING_STALE: &str = "stale";
pub(crate) const SHARING_REGENERATE: &str = "regenerate before use";
pub(crate) const SHARING_CONFLICT_UPPER: &str = "Conflict";
pub(crate) const SHARING_CONFLICT: &str = "conflict";
pub(crate) const SHARING_CHANGED: &str = "Sharing changed";
pub(crate) const SHARING_DENIED_UPPER: &str = "Denied";
pub(crate) const SHARING_DENIED: &str = "denied";
pub(crate) const SHARING_RECIPIENT_CANNOT: &str = "recipient cannot";
#[cfg(feature = "web")]
pub(crate) const DOM_BODY_TAG: &str = "BODY";
pub(crate) const LIMIT_CHARACTERS_SUFFIX: &str = " characters";

pub(crate) const ARTIFACT_PRD: &str = "PRD";

pub(crate) const CONFLICT: &str = "Context changed since you loaded it; reload to compare";
pub(crate) const UNAVAILABLE: &str = "Topic unavailable";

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
        "const handoff = (window.__ideapotFocusHandoff ?? 0); requestAnimationFrame(() => requestAnimationFrame(() => {{ if ((window.__ideapotFocusHandoff ?? 0) !== handoff) return; document.getElementById('{id}')?.focus(); }}));"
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
pub(crate) const DATA_APPROVAL_CONFLICT: &str = "conflict";
pub(crate) const DATA_APPROVAL_IN_FORCE: &str = "in_force";
pub(crate) const DATA_APPROVAL_WITHDRAWN: &str = "withdrawn";
