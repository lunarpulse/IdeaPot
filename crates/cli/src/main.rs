mod bytes;
mod checkpoint;
mod checkpoint_store;
mod civil;
mod connectors_check;
mod deletion;
mod recovery;

use ideapot_adapters::auth::AccountStore;
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
use ideapot_adapters::pg::topic_store::PgTopicStore;
use ideapot_application::ports::{
    AccessReadPort, AiSessionReadPort, CommitPort, WorkbenchReadPort,
};
use ideapot_application::{
    approve_data_processing, handle_open_topic, raise_question_limit, revoke_data_processing,
    ApprovalCriteria, ApproveDataProcessing, OpenTopicRequest, Principal,
    RevokeDataProcessingApproval,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    sha2::{Digest, Sha256},
    Uuid,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("migrate") => migrate().await,
        Some("db-state") => db_state(&args[2..]).await,
        Some("admin") => admin(&args[2..]).await,
        Some("seed") => seed(&args[2..]).await,
        Some("blob-bucket") => blob_bucket(&args[2..]).await,
        Some("connectors") => connectors(&args[2..]).await,
        Some("checkpoint") => std::process::exit(checkpoint::run(&args[2..]).await),
        Some(
            cmd @ ("recovery-init" | "recovery-check" | "recovery-apply" | "recovery-resolve"
            | "recovery-export" | "recovery-import"),
        ) => std::process::exit(recovery::run(cmd, &args[2..]).await),
        Some(cmd @ ("deletion-status" | "deletion-copy" | "deletion-store")) => {
            std::process::exit(deletion::run(cmd, &args[2..]).await)
        }
        Some(cmd) => {
            eprintln!("ideapot-cli: unknown subcommand '{cmd}'");
            eprintln!("Available: admin account|session-limit|topic-member|data-processing|workbench|artifact|sharing|connector-scope · blob-bucket create · checkpoint prepare|sign|public-key|verify|verify-ledger|publish · connectors check · db-state [--embedded] · deletion-status · deletion-copy register|gone|attest · deletion-store bind|check · migrate · recovery-init|check|apply|resolve|export|import · seed");
            std::process::exit(1);
        }
        None => {
            eprintln!("ideapot-cli: subcommand required");
            eprintln!("Available: admin account|session-limit|topic-member|data-processing|workbench|artifact|sharing|connector-scope · blob-bucket create · checkpoint prepare|sign|public-key|verify|verify-ledger|publish · connectors check · db-state [--embedded] · deletion-status · deletion-copy register|gone|attest · deletion-store bind|check · migrate · recovery-init|check|apply|resolve|export|import · seed");
            std::process::exit(1);
        }
    };
    if let Err(error) = result {
        eprintln!("ideapot-cli: {error}");
        std::process::exit(1);
    }
}

async fn migrate() -> Result<(), Box<dyn std::error::Error>> {
    if turso_backend() {
        let (database, _) = open_turso_database().await?;
        ideapot_adapters::turso::migrate(&database).await?;
    } else {
        let pool = database_pool().await?;
        ideapot_adapters::pg::migrate::migrate(&pool).await?;
        pool.close().await;
    }
    Ok(())
}

/// `db-state` output for a live PostgreSQL database.
#[derive(Serialize)]
struct PgDbState {
    backend: &'static str,
    migrations_applied_max: i64,
    migrations_applied_count: i64,
    ledger_event_schema_max: i64,
}

/// `db-state --embedded` output: what this build supports, no database.
#[derive(Serialize)]
struct EmbeddedState {
    migrations_embedded_max: i64,
    event_schema_supported_max: u32,
}

fn embedded_state_line() -> Result<String, serde_json::Error> {
    serde_json::to_string(&EmbeddedState {
        migrations_embedded_max: ideapot_adapters::pg::migrate::embedded_migrations_max(),
        event_schema_supported_max:
            ideapot_adapters::ledger_codec::SUPPORTED_EVENT_SCHEMA_VERSION_MAX,
    })
}

/// `db-state [--embedded]`: one JSON line for the release script's rollback
/// compatibility check. Read-only: it never migrates, writes or takes the
/// migration advisory lock. The Turso backend is a development store and has
/// no report.
async fn db_state(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [flag] if flag == "--embedded" => {
            println!("{}", embedded_state_line()?);
            Ok(())
        }
        [] => {
            if turso_backend() {
                return Err("db-state is only implemented for the PG backend".into());
            }
            let pool = database_pool().await?;
            let state = ideapot_adapters::pg::migrate::read_db_state(&pool).await;
            pool.close().await;
            let state = state?;
            println!(
                "{}",
                serde_json::to_string(&PgDbState {
                    backend: "pg",
                    migrations_applied_max: state.migrations_applied_max,
                    migrations_applied_count: state.migrations_applied_count,
                    ledger_event_schema_max: state.ledger_event_schema_max,
                })?
            );
            Ok(())
        }
        _ => Err("expected: db-state [--embedded]".into()),
    }
}

/// `blob-bucket create`: development and e2e only — creates the configured
/// `IDEAPOT_S3_*` bucket without versioning or object lock (an existing bucket
/// succeeds) and then runs the same AD-12 check the server and daemon run.
/// Servers and the daemon never create buckets.
async fn blob_bucket(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [command] if command == "create" => {
            let settings = ideapot_adapters::s3_blob::S3Settings::from_env()?;
            ideapot_adapters::s3_blob::create_bucket(&settings).await?;
            ideapot_adapters::s3_blob::inspect_bucket(&settings).await?;
            println!("blob bucket '{}' ready", settings.bucket);
            Ok(())
        }
        _ => Err("expected: blob-bucket create".into()),
    }
}

/// `connectors check`: reports each connection's credential state without a
/// value (see `connectors_check`); the exit status is the verdict.
async fn connectors(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let config = std::env::var("IDEAPOT_CONNECTORS_CONFIG").ok();
    let secrets = std::env::var("IDEAPOT_CONNECTOR_SECRETS_DIR").ok();
    let report = connectors_check::run(args, config.as_deref(), secrets.as_deref()).await;
    for line in &report.stdout {
        println!("{line}");
    }
    for line in &report.stderr {
        eprintln!("{line}");
    }
    std::process::exit(report.code)
}

fn turso_backend() -> bool {
    std::env::var("IDEAPOT_BACKEND").as_deref() == Ok("turso")
}

async fn open_turso_database() -> Result<(Arc<turso::Database>, String), Box<dyn std::error::Error>>
{
    let path = std::env::var("IDEAPOT_TURSO_DB_PATH")
        .map_err(|_| "IDEAPOT_TURSO_DB_PATH must be set to a Turso database file path")?;
    let database = ideapot_adapters::turso::open_dev_database(&path).await?;
    Ok((database, path))
}

/// One command's backend bindings: the account store plus the topic commit
/// and read ports, composed from PostgreSQL (default) or the Turso dev
/// backend selected by `IDEAPOT_BACKEND`.
struct Backend {
    accounts: Arc<dyn AccountStore>,
    commit: Arc<dyn CommitPort>,
    content: Arc<dyn ideapot_application::ContentStorePort>,
    /// The deleting role of the content store (the restore's removal pass).
    eraser: Arc<dyn ideapot_application::ContentEraserPort>,
    access: Arc<dyn AccessReadPort>,
    workbench: Arc<dyn WorkbenchReadPort>,
    ai_session: Arc<dyn AiSessionReadPort>,
    data_processing: Arc<dyn ideapot_application::DataProcessingReadPort>,
    ledger_reader: Arc<dyn ideapot_application::ports::LedgerReaderPort>,
    ledger_writer: Arc<dyn ideapot_application::ports::LedgerWriterPort>,
    /// The operator's statements about backup and provider copies (8.8).
    retention: Arc<dyn ideapot_application::RetentionTrackerPort>,
    pg_pool: Option<sqlx::PgPool>,
}

impl Backend {
    /// The command ports every admin command uses. When
    /// `IDEAPOT_RECOVERY_S3_ENDPOINT` configures the recovery record, the
    /// commit port records restricting batches first (13.18), and an
    /// unreadable or uninitialised record refuses the command; unset, nothing
    /// changes.
    async fn open() -> Result<Self, Box<dyn std::error::Error>> {
        let mut backend = Self::open_undecorated().await?;
        backend.commit =
            ideapot_adapters::recovery_s3::recording_commit(backend.commit.clone()).await?;
        Ok(backend)
    }

    /// The same ports with the raw commit port. Only the recovery replay uses
    /// it: replayed events are consequences of effects already in the record.
    async fn open_undecorated() -> Result<Self, Box<dyn std::error::Error>> {
        if turso_backend() {
            let (database, path) = open_turso_database().await?;
            let commit = ideapot_adapters::turso::TursoCommit::new_dev(database.clone(), &path)?
                .with_cursor_codec(Arc::new(
                    ideapot_adapters::cursor::ChaChaCursorToken::from_env()?,
                ));
            let store = Arc::new(ideapot_adapters::turso::TursoTopicStore::new(
                commit.clone(),
            )?);
            Ok(Self {
                accounts: Arc::new(ideapot_adapters::turso::TursoAccounts::new(
                    database.clone(),
                )),
                content: Arc::new(commit.clone()),
                eraser: Arc::new(commit.clone()),
                retention: Arc::new(commit.clone()),
                ledger_reader: Arc::new(ideapot_adapters::turso::TursoLedger::new(&commit)),
                ledger_writer: Arc::new(ideapot_adapters::turso::TursoLedgerWriter::new(&commit)),
                commit: Arc::new(commit),
                access: store.clone(),
                workbench: store.clone(),
                data_processing: store.clone(),
                ai_session: store,
                pg_pool: None,
            })
        } else {
            let pool = database_pool().await?;
            let store = Arc::new(PgTopicStore::from_env(pool.clone())?);
            Ok(Self {
                accounts: Arc::new(ideapot_adapters::pg::accounts::PgAccounts::new(
                    pool.clone(),
                )),
                commit: store.clone(),
                content: store.clone(),
                eraser: store.clone(),
                retention: store.clone(),
                access: store.clone(),
                workbench: store.clone(),
                ledger_reader: Arc::new(ideapot_adapters::pg::ledger::PgLedgerReader::new(
                    pool.clone(),
                )),
                ledger_writer: Arc::new(ideapot_adapters::pg::ledger::PgLedgerWriter::new(
                    pool.clone(),
                )),
                data_processing: store.clone(),
                ai_session: store,
                pg_pool: Some(pool),
            })
        }
    }

    async fn finish(self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(pool) = self.pg_pool {
            pool.close().await;
        }
        Ok(())
    }
}

/// The account-store-only binding for account administration. Account
/// creation and password resets must not require the cursor secret (or any
/// other topic-store prerequisite): they only touch `AccountStore`.
struct AccountBackend {
    accounts: Arc<dyn AccountStore>,
    pg_pool: Option<sqlx::PgPool>,
}

impl AccountBackend {
    async fn open() -> Result<Self, Box<dyn std::error::Error>> {
        if turso_backend() {
            let (database, _) = open_turso_database().await?;
            Ok(Self {
                accounts: Arc::new(ideapot_adapters::turso::TursoAccounts::new(database)),
                pg_pool: None,
            })
        } else {
            let pool = database_pool().await?;
            Ok(Self {
                accounts: Arc::new(ideapot_adapters::pg::accounts::PgAccounts::new(
                    pool.clone(),
                )),
                pg_pool: Some(pool),
            })
        }
    }

    async fn finish(self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(pool) = self.pg_pool {
            pool.close().await;
        }
        Ok(())
    }
}

async fn admin(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    match args.first().map(String::as_str) {
        Some("account") => admin_account(args).await,
        Some("session-limit") => admin_session_limit(args).await,
        Some("topic-member") => admin_topic_member(args).await,
        Some("workbench") => admin_workbench(args).await,
        Some("artifact") => admin_artifact(args).await,
        Some("sharing") => admin_sharing(args).await,
        Some("connector-scope") => admin_connector_scope(args).await,
        Some("data-processing") if args.get(1).map(String::as_str) == Some("approve") => {
            admin_approve_data_processing(args).await
        }
        Some("data-processing") if args.get(1).map(String::as_str) == Some("revoke") => {
            admin_revoke_data_processing(args).await
        }
        _ => Err("expected: admin account create|reset, admin session-limit, admin topic-member admit|remove|relate, admin workbench --as <handle> --command <file>, admin artifact import|link|impacts, admin sharing admin add|remove or default get|set, admin connector-scope grant|revoke|list, or admin data-processing approve|revoke".into()),
    }
}

#[derive(Debug)]
struct SharingCommand<'a> {
    handle: &'a str,
    operation: SharingOperation<'a>,
}

#[derive(Debug)]
enum SharingOperation<'a> {
    DesignateAdmin {
        account: &'a str,
        add: bool,
        command_id: Option<Uuid>,
    },
    GetDefault {
        topic_id: Option<Uuid>,
    },
    SetDefault {
        scope: ideapot_application::sharing_policy::SharingScope,
        audience: ideapot_application::sharing_policy::SharingAudience,
        command_id: Option<Uuid>,
    },
}

/// Validate the complete sharing command before opening any backend. In particular,
/// an unrecognized topic flag must never fall back to a workspace-wide mutation.
fn parse_sharing_command(args: &[String]) -> Result<SharingCommand<'_>, String> {
    use ideapot_application::sharing_policy::{SharingAudience, SharingScope};

    let (group, action, flags) = match args {
        [sharing, group, action, flags @ ..]
            if sharing == "sharing"
                && matches!(
                    (group.as_str(), action.as_str()),
                    ("admin", "add" | "remove") | ("default", "get" | "set")
                ) =>
        {
            (group.as_str(), action.as_str(), flags)
        }
        _ => return Err("expected: admin sharing admin add|remove --as <handle> --account <handle> [--command-id <uuid>]; admin sharing default get --as <handle> [--topic <uuid>]; admin sharing default set --as <handle> [--topic <uuid>] --audience 'Only me'|'Topic members' [--command-id <uuid>]".into()),
    };
    let mut handle = None;
    let mut account = None;
    let mut topic = None;
    let mut audience = None;
    let mut command_id = None;
    let mut remaining = flags;
    while let Some((flag, rest)) = remaining.split_first() {
        let slot = match flag.as_str() {
            "--as" => &mut handle,
            "--account" if group == "admin" => &mut account,
            "--topic" if group == "default" => &mut topic,
            "--audience" if group == "default" && action == "set" => &mut audience,
            "--command-id" if action != "get" => &mut command_id,
            "--account" | "--topic" | "--audience" | "--command-id" => {
                return Err(format!(
                    "{flag} is not supported for sharing {group} {action}"
                ));
            }
            _ => return Err(format!("unknown sharing argument {flag}")),
        };
        if slot.is_some() {
            return Err(format!("duplicate {flag}"));
        }
        let (value, rest) = rest
            .split_first()
            .filter(|(value, _)| !value.starts_with("--") && !value.trim().is_empty())
            .ok_or_else(|| format!("missing value for {flag}"))?;
        *slot = Some(value.as_str());
        remaining = rest;
    }
    let handle = handle.ok_or("missing --as")?;
    let command_id = command_id
        .map(|value| {
            value
                .parse::<Uuid>()
                .map_err(|_| "invalid --command-id UUID")
        })
        .transpose()?;
    let topic_id = topic
        .map(|value| value.parse::<Uuid>().map_err(|_| "invalid --topic UUID"))
        .transpose()?;
    let operation = match (group, action) {
        ("admin", action) => SharingOperation::DesignateAdmin {
            account: account.ok_or("missing --account")?,
            add: action == "add",
            command_id,
        },
        ("default", "get") => SharingOperation::GetDefault { topic_id },
        ("default", "set") => SharingOperation::SetDefault {
            scope: topic_id.map_or(SharingScope::Workspace, |topic_id| SharingScope::Topic {
                topic_id,
            }),
            audience: match audience.ok_or("missing --audience")? {
                "Only me" => SharingAudience::OnlyMe,
                "Topic members" => SharingAudience::TopicMembers,
                _ => return Err("invalid --audience: expected 'Only me' or 'Topic members'".into()),
            },
            command_id,
        },
        _ => unreachable!(),
    };
    Ok(SharingCommand { handle, operation })
}

#[cfg(test)]
mod sharing_command_tests {
    use super::{parse_sharing_command, SharingOperation};
    use ideapot_application::sharing_policy::{SharingAudience, SharingScope};
    use ideapot_kernel::Uuid;

    const TOPIC: &str = "00000000-0000-4000-8000-000000000001";
    const COMMAND_ID: &str = "00000000-0000-4000-8000-000000000002";
    const COMMANDS: &[(&[&str], &[&str])] = &[
        (
            &[
                "sharing",
                "admin",
                "add",
                "--as",
                "admin",
                "--account",
                "member",
            ],
            &["--as", "--account", "--command-id"],
        ),
        (
            &[
                "sharing",
                "admin",
                "remove",
                "--as",
                "admin",
                "--account",
                "member",
            ],
            &["--as", "--account", "--command-id"],
        ),
        (
            &["sharing", "default", "get", "--as", "admin"],
            &["--as", "--topic"],
        ),
        (
            &[
                "sharing",
                "default",
                "set",
                "--as",
                "admin",
                "--audience",
                "Topic members",
            ],
            &["--as", "--topic", "--audience", "--command-id"],
        ),
    ];

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn designation_parses_both_actions_with_optional_command_id() {
        for action in ["add", "remove"] {
            for with_command_id in [false, true] {
                let mut input = args(&[
                    "sharing",
                    "admin",
                    action,
                    "--account",
                    "member",
                    "--as",
                    "admin",
                ]);
                if with_command_id {
                    input.extend(args(&["--command-id", COMMAND_ID]));
                }
                let parsed = parse_sharing_command(&input).unwrap();
                assert_eq!(parsed.handle, "admin");
                match parsed.operation {
                    SharingOperation::DesignateAdmin {
                        account,
                        add,
                        command_id,
                    } => {
                        assert_eq!(account, "member");
                        assert_eq!(add, action == "add");
                        assert_eq!(
                            command_id,
                            with_command_id.then(|| COMMAND_ID.parse::<Uuid>().unwrap())
                        );
                    }
                    other => panic!("expected designation, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn default_get_parses_workspace_and_topic_forms() {
        for with_topic in [false, true] {
            let mut input = args(&["sharing", "default", "get"]);
            if with_topic {
                input.extend(args(&["--topic", TOPIC]));
            }
            input.extend(args(&["--as", "admin"]));
            let parsed = parse_sharing_command(&input).unwrap();
            assert_eq!(parsed.handle, "admin");
            match parsed.operation {
                SharingOperation::GetDefault { topic_id } => {
                    assert_eq!(topic_id, with_topic.then(|| TOPIC.parse::<Uuid>().unwrap()))
                }
                other => panic!("expected default get, got {other:?}"),
            }
        }
    }

    #[test]
    fn default_set_parses_both_audiences_scopes_and_optional_command_id() {
        for audience in ["Only me", "Topic members"] {
            for with_topic in [false, true] {
                for with_command_id in [false, true] {
                    let mut input = args(&[
                        "sharing",
                        "default",
                        "set",
                        "--audience",
                        audience,
                        "--as",
                        "admin",
                    ]);
                    if with_topic {
                        input.extend(args(&["--topic", TOPIC]));
                    }
                    if with_command_id {
                        input.extend(args(&["--command-id", COMMAND_ID]));
                    }
                    let parsed = parse_sharing_command(&input).unwrap();
                    assert_eq!(parsed.handle, "admin");
                    match parsed.operation {
                        SharingOperation::SetDefault {
                            scope,
                            audience: parsed_audience,
                            command_id,
                        } => {
                            match scope {
                                SharingScope::Workspace => assert!(!with_topic),
                                SharingScope::Topic { topic_id } => {
                                    assert!(with_topic);
                                    assert_eq!(topic_id, TOPIC.parse::<Uuid>().unwrap());
                                }
                            }
                            assert!(matches!(
                                (audience, parsed_audience),
                                ("Only me", SharingAudience::OnlyMe)
                                    | ("Topic members", SharingAudience::TopicMembers)
                            ));
                            assert_eq!(
                                command_id,
                                with_command_id.then(|| COMMAND_ID.parse::<Uuid>().unwrap())
                            );
                        }
                        other => panic!("expected default set, got {other:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn topic_flag_typo_is_rejected_for_every_operation() {
        for (command, _) in COMMANDS {
            let mut input = args(command);
            input.extend(args(&["--topics", TOPIC]));
            assert_eq!(
                parse_sharing_command(&input).unwrap_err(),
                "unknown sharing argument --topics"
            );
        }
    }

    #[test]
    fn every_operation_rejects_unknown_and_positional_arguments() {
        for (command, _) in COMMANDS {
            for unknown in ["--unknown", "--topic=bad", "-x", "extra"] {
                let mut input = args(command);
                input.push(unknown.to_owned());
                assert_eq!(
                    parse_sharing_command(&input).unwrap_err(),
                    format!("unknown sharing argument {unknown}")
                );
            }
        }
    }

    #[test]
    fn every_operation_rejects_duplicate_supported_flags() {
        for (command, supported) in COMMANDS {
            for &flag in *supported {
                let mut input = args(command);
                // Optional flags need their first occurrence before the duplicate.
                if !input.iter().any(|value| value == flag) {
                    input.extend(args(&[flag, TOPIC]));
                }
                input.extend(args(&[flag, TOPIC]));
                assert_eq!(
                    parse_sharing_command(&input).unwrap_err(),
                    format!("duplicate {flag}")
                );
            }
        }
    }

    #[test]
    fn every_operation_rejects_inapplicable_flags() {
        for (command, supported) in COMMANDS {
            for flag in ["--account", "--topic", "--audience", "--command-id"] {
                if supported.contains(&flag) {
                    continue;
                }
                let mut input = args(command);
                input.extend(args(&[flag, TOPIC]));
                assert_eq!(
                    parse_sharing_command(&input).unwrap_err(),
                    format!(
                        "{flag} is not supported for sharing {} {}",
                        command[1], command[2]
                    )
                );
            }
        }
    }

    #[test]
    fn every_operation_requires_its_required_arguments() {
        for (command, _) in COMMANDS {
            for omitted in command[3..].as_chunks::<2>().0 {
                let mut input = args(&command[..3]);
                for pair in command[3..].as_chunks::<2>().0 {
                    if pair[0] != omitted[0] {
                        input.extend(args(pair));
                    }
                }
                assert_eq!(
                    parse_sharing_command(&input).unwrap_err(),
                    format!("missing {}", omitted[0])
                );
            }
        }
    }

    #[test]
    fn every_supported_flag_requires_a_nonempty_value_not_another_flag() {
        for (command, supported) in COMMANDS {
            for &flag in *supported {
                for suffix in [&[][..], &[""][..], &["   "][..], &["--as", "admin"][..]] {
                    let mut input = args(&command[..3]);
                    input.push(flag.to_owned());
                    input.extend(args(suffix));
                    assert_eq!(
                        parse_sharing_command(&input).unwrap_err(),
                        format!("missing value for {flag}")
                    );
                }
            }
        }
    }

    #[test]
    fn malformed_ids_are_rejected_where_supported() {
        for (command, supported) in COMMANDS {
            for flag in ["--topic", "--command-id"] {
                if !supported.contains(&flag) {
                    continue;
                }
                let mut input = args(command);
                input.extend(args(&[flag, "not-a-uuid"]));
                assert_eq!(
                    parse_sharing_command(&input).unwrap_err(),
                    format!("invalid {flag} UUID")
                );
            }
        }
    }

    #[test]
    fn default_set_rejects_malformed_audiences() {
        for audience in ["only me", "topic members", "Public", "Only me ", "Topic"] {
            let input = args(&[
                "sharing",
                "default",
                "set",
                "--as",
                "admin",
                "--audience",
                audience,
            ]);
            assert_eq!(
                parse_sharing_command(&input).unwrap_err(),
                "invalid --audience: expected 'Only me' or 'Topic members'"
            );
        }
    }

    #[test]
    fn incomplete_or_unknown_operations_are_rejected() {
        for input in [
            &[][..],
            &["sharing"][..],
            &["sharing", "admin"][..],
            &["sharing", "default"][..],
            &["sharing", "admin", "get"][..],
            &["sharing", "default", "remove"][..],
            &["sharing", "unknown", "set"][..],
            &["other", "default", "get"][..],
        ] {
            assert!(parse_sharing_command(&args(input)).is_err(), "{input:?}");
        }
    }
}

/// The local-account store contains Human login accounts only. Resolve both
/// handles here, inside the trusted CLI boundary, never arbitrary actor UUIDs.
async fn admin_sharing(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use ideapot_application::services::sharing_policy::{
        designate_sharing_admin, read_sharing_policy, read_workspace_sharing_default,
        set_sharing_default, SharingPolicyCommandPorts,
    };
    let command = parse_sharing_command(args)?;
    let backend = Backend::open().await?;
    let principal_id = backend
        .accounts
        .account_id(command.handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("sharing request failed")?;
    let principal = admin_principal(principal_id);
    let clock = SystemClock::default();
    let ports = SharingPolicyCommandPorts {
        commit: backend.commit.as_ref(),
        ledger: backend.ledger_reader.as_ref(),
        ids: &UuidV7Id,
        clock: &clock,
    };
    match command.operation {
        SharingOperation::DesignateAdmin {
            account: account_handle,
            add,
            command_id,
        } => {
            let account = backend
                .accounts
                .account_id(account_handle)
                .await
                .map_err(|error| std::io::Error::other(error.to_string()))?
                .ok_or("sharing request failed")?;
            designate_sharing_admin(
                ports,
                &principal,
                account,
                add,
                command_id.unwrap_or_else(|| ideapot_application::IdPort::next_uuid(&UuidV7Id)),
            )
            .await
            .map_err(|_| "sharing request failed")?;
            let action = if add { "add" } else { "remove" };
            println!("sharing admin {action} recorded for {account}");
        }
        SharingOperation::GetDefault { topic_id } => {
            let policy = if let Some(topic_id) = topic_id {
                read_sharing_policy(
                    backend.ledger_reader.as_ref(),
                    backend.access.as_ref(),
                    &principal,
                    topic_id,
                )
                .await
            } else {
                read_workspace_sharing_default(backend.ledger_reader.as_ref(), &principal).await
            }
            .map_err(|_| "sharing request failed")?;
            println!("{}", serde_json::to_string(&policy)?);
        }
        SharingOperation::SetDefault {
            scope,
            audience,
            command_id,
        } => {
            set_sharing_default(
                ports,
                backend.access.as_ref(),
                &principal,
                scope,
                audience,
                command_id.unwrap_or_else(|| ideapot_application::IdPort::next_uuid(&UuidV7Id)),
                None,
            )
            .await
            .map_err(|_| "sharing request failed")?;
            println!("sharing default recorded");
        }
    }
    backend.finish().await?;
    Ok(())
}

/// The usage of `admin connector-scope`; a malformed command exits 2.
const CONNECTOR_SCOPE_USAGE: &str = "expected: admin connector-scope grant|revoke --as <handle> --topic <uuid> --connection <id> (--origin <origin> [--path-prefix <prefix>] | --repository <owner/name> [--path-prefix <prefix>] | --channel <id>) [--command-id <uuid>]; admin connector-scope list --as <handle> --topic <uuid>";

#[derive(Debug)]
struct ConnectorScopeCommand<'a> {
    handle: &'a str,
    topic_id: Uuid,
    operation: ConnectorScopeOperation<'a>,
}

#[derive(Debug)]
enum ConnectorScopeOperation<'a> {
    Change {
        grant: bool,
        connection: &'a str,
        target: ideapot_application::ScopeTarget,
        path_prefix: Option<&'a str>,
        command_id: Option<Uuid>,
    },
    List,
}

/// Validate the complete connector-scope command before opening any backend:
/// an unknown, duplicate, inapplicable or empty flag is refused.
fn parse_connector_scope_command(args: &[String]) -> Result<ConnectorScopeCommand<'_>, String> {
    let (action, flags) = match args {
        [group, action, flags @ ..]
            if group == "connector-scope"
                && matches!(action.as_str(), "grant" | "revoke" | "list") =>
        {
            (action.as_str(), flags)
        }
        _ => return Err(CONNECTOR_SCOPE_USAGE.into()),
    };
    let list = action == "list";
    let mut handle = None;
    let mut topic = None;
    let mut connection = None;
    let mut origin = None;
    let mut repository = None;
    let mut channel = None;
    let mut path_prefix = None;
    let mut command_id = None;
    let mut remaining = flags;
    while let Some((flag, rest)) = remaining.split_first() {
        let slot = match flag.as_str() {
            "--as" => &mut handle,
            "--topic" => &mut topic,
            "--connection" if !list => &mut connection,
            "--origin" if !list => &mut origin,
            "--repository" if !list => &mut repository,
            "--channel" if !list => &mut channel,
            "--path-prefix" if !list => &mut path_prefix,
            "--command-id" if !list => &mut command_id,
            "--connection" | "--origin" | "--repository" | "--channel" | "--path-prefix"
            | "--command-id" => {
                return Err(format!(
                    "{flag} is not supported for connector-scope {action}"
                ));
            }
            _ => return Err(format!("unknown connector-scope argument {flag}")),
        };
        if slot.is_some() {
            return Err(format!("duplicate {flag}"));
        }
        let (value, rest) = rest
            .split_first()
            .filter(|(value, _)| !value.starts_with("--") && !value.trim().is_empty())
            .ok_or_else(|| format!("missing value for {flag}"))?;
        *slot = Some(value.as_str());
        remaining = rest;
    }
    let handle = handle.ok_or("missing --as")?;
    let topic_text = topic.ok_or("missing --topic")?;
    let operation = if list {
        ConnectorScopeOperation::List
    } else {
        ConnectorScopeOperation::Change {
            grant: action == "grant",
            connection: connection.ok_or("missing --connection")?,
            target: match (origin, repository, channel) {
                (Some(origin), None, None) => {
                    ideapot_application::ScopeTarget::Origin(origin.to_owned())
                }
                (None, Some(repository), None) => {
                    ideapot_application::ScopeTarget::Repository(repository.to_owned())
                }
                (None, None, Some(channel)) => {
                    ideapot_application::ScopeTarget::Channel(channel.to_owned())
                }
                (None, None, None) => {
                    return Err("missing --origin, --repository or --channel".into())
                }
                _ => return Err("--origin, --repository and --channel exclude each other".into()),
            },
            path_prefix,
            command_id: command_id
                .map(|value: &str| {
                    value
                        .parse::<Uuid>()
                        .map_err(|_| "invalid --command-id UUID")
                })
                .transpose()?,
        }
    };
    let topic_id = topic_text
        .parse::<Uuid>()
        .map_err(|_| "invalid --topic UUID")?;
    Ok(ConnectorScopeCommand {
        handle,
        topic_id,
        operation,
    })
}

/// A usage or configuration error: one line on stderr, exit status 2.
fn usage_exit(message: &str) -> ! {
    eprintln!("ideapot-cli: {message}");
    std::process::exit(2)
}

/// The operator's connection configuration, or exit status 2 with one line.
async fn connector_scope_config() -> ideapot_application::connectors_config::ConnectorsConfig {
    let Some(path) = std::env::var("IDEAPOT_CONNECTORS_CONFIG")
        .ok()
        .filter(|path| !path.trim().is_empty())
    else {
        usage_exit("connector configuration is not set (IDEAPOT_CONNECTORS_CONFIG)");
    };
    let Ok(text) = tokio::fs::read_to_string(&path).await else {
        usage_exit("connectors config: the file could not be read");
    };
    ideapot_application::connectors_config::ConnectorsConfig::parse(&text)
        .unwrap_or_else(|error| usage_exit(&error))
}

/// What a failed scope command says: nothing but the fixed sentence of a
/// refused input.
fn connector_scope_failure(
    error: &ideapot_application::ConnectorScopeError,
) -> Box<dyn std::error::Error> {
    match error {
        ideapot_application::ConnectorScopeError::Invalid(sentence) => {
            format!("connector scope request failed: {sentence}").into()
        }
        _ => "connector scope request failed".into(),
    }
}

/// Allows, withdraws or lists the connector scopes of a topic. The account
/// handle is resolved here, inside the trusted CLI boundary; the service
/// requires it to be a sharing administrator and a member of the topic.
async fn admin_connector_scope(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use ideapot_application::{
        check_connector_scope_request, grant_connector_scope, read_connector_scopes,
        revoke_connector_scope, ConnectorScopeCommandPorts, ConnectorScopeOutcome,
        ConnectorScopeRequest,
    };
    let command = parse_connector_scope_command(args).unwrap_or_else(|error| usage_exit(&error));
    let config = connector_scope_config().await;
    let change = match command.operation {
        ConnectorScopeOperation::Change {
            grant,
            connection,
            target,
            path_prefix,
            command_id,
        } => {
            let request = ConnectorScopeRequest {
                topic_id: command.topic_id,
                command_id: command_id
                    .unwrap_or_else(|| ideapot_application::IdPort::next_uuid(&UuidV7Id)),
                connection: connection.to_owned(),
                target,
                path_prefix: path_prefix.map(str::to_owned),
            };
            // A refused input never opens a backend.
            check_connector_scope_request(&config, &request)
                .map_err(|error| connector_scope_failure(&error))?;
            Some((grant, request))
        }
        ConnectorScopeOperation::List => None,
    };
    let backend = Backend::open().await?;
    let principal_id = backend
        .accounts
        .account_id(command.handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("connector scope request failed")?;
    let principal = admin_principal(principal_id);
    let clock = SystemClock::default();
    let ports = ConnectorScopeCommandPorts {
        commit: backend.commit.as_ref(),
        reads: backend.workbench.as_ref(),
        ledger: backend.ledger_reader.as_ref(),
        content: backend.content.as_ref(),
        ids: &UuidV7Id,
        clock: &clock,
    };
    match change {
        Some((grant, request)) => {
            let outcome = if grant {
                grant_connector_scope(&ports, &config, &principal, request).await
            } else {
                revoke_connector_scope(&ports, &config, &principal, request).await
            }
            .map_err(|error| connector_scope_failure(&error))?;
            println!(
                "{}",
                match outcome {
                    ConnectorScopeOutcome::Granted => "connector scope grant recorded",
                    ConnectorScopeOutcome::AlreadyGranted => "connector scope already granted",
                    ConnectorScopeOutcome::Revoked => "connector scope revoke recorded",
                }
            );
        }
        None => {
            let scopes = read_connector_scopes(
                backend.ledger_reader.as_ref(),
                backend.access.as_ref(),
                backend.content.as_ref(),
                &config,
                &principal,
                command.topic_id,
            )
            .await
            .map_err(|error| connector_scope_failure(&error))?;
            println!("{}", serde_json::to_string(&scopes)?);
        }
    }
    backend.finish().await?;
    Ok(())
}

#[cfg(test)]
mod connector_scope_command_tests {
    use super::{parse_connector_scope_command, ConnectorScopeOperation};
    use ideapot_application::ScopeTarget;
    use ideapot_kernel::Uuid;

    const TOPIC: &str = "00000000-0000-4000-8000-000000000001";
    const COMMAND_ID: &str = "00000000-0000-4000-8000-000000000002";
    /// Each command in its shortest valid form and every flag it supports.
    const COMMANDS: &[(&[&str], &[&str])] = &[
        (
            &[
                "connector-scope",
                "grant",
                "--as",
                "admin",
                "--topic",
                TOPIC,
                "--connection",
                "fake-docs",
                "--origin",
                "http://connector-fake:8090",
            ],
            &[
                "--as",
                "--topic",
                "--connection",
                "--origin",
                "--repository",
                "--channel",
                "--path-prefix",
                "--command-id",
            ],
        ),
        (
            &[
                "connector-scope",
                "revoke",
                "--as",
                "admin",
                "--topic",
                TOPIC,
                "--connection",
                "fake-docs",
                "--origin",
                "http://connector-fake:8090",
            ],
            &[
                "--as",
                "--topic",
                "--connection",
                "--origin",
                "--repository",
                "--channel",
                "--path-prefix",
                "--command-id",
            ],
        ),
        (
            &["connector-scope", "list", "--as", "admin", "--topic", TOPIC],
            &["--as", "--topic"],
        ),
    ];
    const ALL_FLAGS: [&str; 8] = [
        "--as",
        "--topic",
        "--connection",
        "--origin",
        "--repository",
        "--channel",
        "--path-prefix",
        "--command-id",
    ];

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn grant_and_revoke_parse_every_optional_flag() {
        for action in ["grant", "revoke"] {
            let input = args(&[
                "connector-scope",
                action,
                "--command-id",
                COMMAND_ID,
                "--path-prefix",
                "/docs/scoped/",
                "--origin",
                "http://connector-fake:8090",
                "--connection",
                "fake-docs",
                "--topic",
                TOPIC,
                "--as",
                "admin",
            ]);
            let parsed = parse_connector_scope_command(&input).unwrap();
            assert_eq!(parsed.handle, "admin");
            assert_eq!(parsed.topic_id, TOPIC.parse::<Uuid>().unwrap());
            match parsed.operation {
                ConnectorScopeOperation::Change {
                    grant,
                    connection,
                    target,
                    path_prefix,
                    command_id,
                } => {
                    assert_eq!(grant, action == "grant");
                    assert_eq!(connection, "fake-docs");
                    assert_eq!(
                        target,
                        ScopeTarget::Origin("http://connector-fake:8090".into())
                    );
                    assert_eq!(path_prefix, Some("/docs/scoped/"));
                    assert_eq!(command_id, Some(COMMAND_ID.parse::<Uuid>().unwrap()));
                }
                other => panic!("expected a change, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_git_scope_names_a_repository_instead_of_an_origin() {
        let input = args(&[
            "connector-scope",
            "grant",
            "--as",
            "admin",
            "--topic",
            TOPIC,
            "--connection",
            "fake-git",
            "--repository",
            "team/handbook",
            "--path-prefix",
            "/docs/",
        ]);
        let parsed = parse_connector_scope_command(&input).unwrap();
        match parsed.operation {
            ConnectorScopeOperation::Change {
                connection,
                target,
                path_prefix,
                ..
            } => {
                assert_eq!(connection, "fake-git");
                assert_eq!(target, ScopeTarget::Repository("team/handbook".into()));
                assert_eq!(path_prefix, Some("/docs/"));
            }
            other => panic!("expected a change, got {other:?}"),
        }
        // Two targets at once are refused whichever comes first.
        for extra in [
            ["--origin", "http://connector-fake:8090"],
            ["--repository", "team/other"],
            ["--channel", "C0ABCDEFGH"],
        ] {
            let mut both = input.clone();
            both.extend(args(&extra));
            let error = parse_connector_scope_command(&both).unwrap_err();
            assert!(
                error == "--origin, --repository and --channel exclude each other"
                    || error == "duplicate --repository",
                "{error}"
            );
        }
        let mut list = args(COMMANDS[2].0);
        list.extend(args(&["--repository", "team/handbook"]));
        assert_eq!(
            parse_connector_scope_command(&list).unwrap_err(),
            "--repository is not supported for connector-scope list"
        );
    }

    #[test]
    fn a_slack_scope_names_a_channel() {
        for channel in ["C0ABCDEFGH", "D0ABCDEFGH", "not an id"] {
            // The parser only separates the flags; the id is judged against the
            // configuration by the command that runs next.
            let input = args(&[
                "connector-scope",
                "revoke",
                "--as",
                "admin",
                "--topic",
                TOPIC,
                "--connection",
                "fake-slack",
                "--channel",
                channel,
            ]);
            let parsed = parse_connector_scope_command(&input).unwrap();
            match parsed.operation {
                ConnectorScopeOperation::Change {
                    grant,
                    connection,
                    target,
                    path_prefix,
                    ..
                } => {
                    assert!(!grant);
                    assert_eq!(connection, "fake-slack");
                    assert_eq!(target, ScopeTarget::Channel(channel.into()));
                    assert_eq!(path_prefix, None);
                }
                other => panic!("expected a change, got {other:?}"),
            }
        }
        let mut list = args(COMMANDS[2].0);
        list.extend(args(&["--channel", "C0ABCDEFGH"]));
        assert_eq!(
            parse_connector_scope_command(&list).unwrap_err(),
            "--channel is not supported for connector-scope list"
        );
    }

    #[test]
    fn the_usage_offers_a_path_prefix_only_beside_an_origin_or_a_repository() {
        let usage =
            parse_connector_scope_command(&args(&["connector-scope", "bogus"])).unwrap_err();
        assert_eq!(usage, crate::CONNECTOR_SCOPE_USAGE);
        assert!(
            usage.contains("--origin <origin> [--path-prefix <prefix>] |"),
            "{usage}"
        );
        assert!(
            usage.contains("--repository <owner/name> [--path-prefix <prefix>] |"),
            "{usage}"
        );
        assert!(usage.contains("| --channel <id>)"), "{usage}");
        assert_eq!(usage.matches("--path-prefix").count(), 2, "{usage}");
    }

    #[test]
    fn optional_flags_default_to_none() {
        let binding = args(COMMANDS[0].0);
        let parsed = parse_connector_scope_command(&binding).unwrap();
        match parsed.operation {
            ConnectorScopeOperation::Change {
                path_prefix,
                command_id,
                ..
            } => assert_eq!((path_prefix, command_id), (None, None)),
            other => panic!("expected a change, got {other:?}"),
        }
    }

    #[test]
    fn list_parses_with_handle_and_topic_only() {
        let binding = args(COMMANDS[2].0);
        let parsed = parse_connector_scope_command(&binding).unwrap();
        assert_eq!(parsed.handle, "admin");
        assert_eq!(parsed.topic_id, TOPIC.parse::<Uuid>().unwrap());
        assert!(matches!(parsed.operation, ConnectorScopeOperation::List));
    }

    #[test]
    fn every_operation_rejects_unknown_and_positional_arguments() {
        for (command, _) in COMMANDS {
            for unknown in ["--unknown", "--topics", "--topic=bad", "-x", "extra"] {
                let mut input = args(command);
                input.push(unknown.to_owned());
                assert_eq!(
                    parse_connector_scope_command(&input).unwrap_err(),
                    format!("unknown connector-scope argument {unknown}")
                );
            }
        }
    }

    #[test]
    fn every_operation_rejects_duplicate_supported_flags() {
        for (command, supported) in COMMANDS {
            for &flag in *supported {
                let mut input = args(command);
                // An optional flag needs its first occurrence before the duplicate.
                if !input.iter().any(|value| value == flag) {
                    input.extend(args(&[flag, "/docs/"]));
                }
                input.extend(args(&[flag, "/docs/"]));
                assert_eq!(
                    parse_connector_scope_command(&input).unwrap_err(),
                    format!("duplicate {flag}")
                );
            }
        }
    }

    #[test]
    fn every_operation_rejects_inapplicable_flags() {
        for (command, supported) in COMMANDS {
            for flag in ALL_FLAGS {
                if supported.contains(&flag) {
                    continue;
                }
                let mut input = args(command);
                input.extend(args(&[flag, "/docs/"]));
                assert_eq!(
                    parse_connector_scope_command(&input).unwrap_err(),
                    format!("{flag} is not supported for connector-scope {}", command[1])
                );
            }
        }
    }

    #[test]
    fn every_operation_requires_its_required_arguments() {
        for (command, _) in COMMANDS {
            for omitted in command[2..].as_chunks::<2>().0 {
                let mut input = args(&command[..2]);
                for pair in command[2..].as_chunks::<2>().0 {
                    if pair[0] != omitted[0] {
                        input.extend(args(pair));
                    }
                }
                let expected = match omitted[0] {
                    "--origin" => "missing --origin, --repository or --channel".to_owned(),
                    flag => format!("missing {flag}"),
                };
                assert_eq!(parse_connector_scope_command(&input).unwrap_err(), expected);
            }
        }
    }

    #[test]
    fn every_supported_flag_requires_a_nonempty_value_not_another_flag() {
        for (command, supported) in COMMANDS {
            for &flag in *supported {
                for suffix in [&[][..], &[""][..], &["   "][..], &["--as", "admin"][..]] {
                    let mut input = args(&command[..2]);
                    input.push(flag.to_owned());
                    input.extend(args(suffix));
                    assert_eq!(
                        parse_connector_scope_command(&input).unwrap_err(),
                        format!("missing value for {flag}")
                    );
                }
            }
        }
    }

    #[test]
    fn malformed_ids_are_rejected() {
        let with = |flag: &str, value: &str| {
            let mut input = args(COMMANDS[0].0);
            let position = input.iter().position(|item| item == flag);
            match position {
                Some(position) => input[position + 1] = value.to_owned(),
                None => input.extend(args(&[flag, value])),
            }
            input
        };
        for flag in ["--topic", "--command-id"] {
            assert_eq!(
                parse_connector_scope_command(&with(flag, "not-a-uuid")).unwrap_err(),
                format!("invalid {flag} UUID")
            );
        }
        let list = args(&["connector-scope", "list", "--as", "admin", "--topic", "x"]);
        assert_eq!(
            parse_connector_scope_command(&list).unwrap_err(),
            "invalid --topic UUID"
        );
    }

    #[test]
    fn incomplete_or_unknown_operations_are_rejected() {
        for input in [
            &[][..],
            &["connector-scope"][..],
            &["connector-scope", "get"][..],
            &["connector-scope", "add", "--as", "admin"][..],
            &["sharing", "grant"][..],
            &["other", "list"][..],
        ] {
            assert!(
                parse_connector_scope_command(&args(input)).is_err(),
                "{input:?}"
            );
        }
    }
}

async fn admin_workbench(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    // `IDEAPOT_INPUT_BUDGET_PATH`: a bad file stops the command, never a silent fallback.
    ideapot_adapters::input_budget_file::install_from_env()?;
    let handle = argument(args, "--as")?;
    let path = argument(args, "--command")?;
    let request: ideapot_wire::WorkbenchCommandWire =
        serde_json::from_slice(&tokio::fs::read(path).await?)
            .map_err(|_| "workbench request failed")?;
    // Only a deletion request is followed by the removal pass (8.19).
    let requested_deletion = match &request.action {
        ideapot_wire::WorkbenchActionWire::RequestMaterialDeletion { material_id } => {
            Some((request.topic_id, *material_id))
        }
        _ => None,
    };
    let backend = Backend::open().await?;
    let principal_id = backend
        .accounts
        .account_id(handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("workbench request failed")?;
    // The deleting role also serves the command, so a store that cannot be
    // opened still stops it before it commits.
    let identity = ideapot_adapters::blob_backend::blob_identity_store_from_env().await?;
    let blobs: Arc<dyn ideapot_application::BlobStorePort> = identity.clone();
    let result = ideapot_application::services::workbench::handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: backend.commit.as_ref(),
            reads: backend.workbench.clone(),
            access: backend.access.clone(),
            blobs: blobs.as_ref(),
            content_store: backend.content.as_ref(),
            extraction: &ideapot_adapters::extraction::DocumentExtractor::new(
                ideapot_application::input_budget::input_budget(),
            ),
            ids: &UuidV7Id,
            clock: &SystemClock::default(),
        },
        &admin_principal(principal_id),
        request,
    )
    .await
    .map_err(|_| "workbench request failed")?;
    println!("{}", serde_json::to_string(&result)?);
    if let Some((topic_id, material_id)) = requested_deletion {
        // The command's writes went through the plain store; the removal pass
        // reads absence only from the store the ledger is bound to (8.30).
        let bound = deletion::bound_eraser(&backend, identity).await;
        let line = deletion::removal_after_request(
            &backend,
            Some(&bound),
            principal_id,
            topic_id,
            material_id,
        )
        .await;
        eprintln!("{line}");
    }
    backend.finish().await?;
    Ok(())
}

/// Trusted CLI-only artifact administration; topic operations still authorize membership.
async fn admin_artifact(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use ideapot_application::services::artifact_handler::{
        artifact_impacts, handle_import_artifact, handle_link_artifact, ArtifactCommandInput,
        ArtifactLinkPorts, ArtifactLinkRequest,
    };
    let handle = argument(args, "--as")?;
    let backend = Backend::open().await?;
    let principal_id = backend
        .accounts
        .account_id(handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("artifact request failed")?;
    let principal = admin_principal(principal_id);
    match args.get(1).map(String::as_str) {
        Some("import") => {
            let artifact_id = ideapot_application::IdPort::next_uuid(&UuidV7Id);
            handle_import_artifact(
                backend.ledger_writer.as_ref(),
                backend.ledger_reader.as_ref(),
                &ideapot_adapters::local_file::LocalFileAdapter::new(),
                ArtifactCommandInput {
                    stream_id: artifact_id,
                    command_id: ideapot_application::IdPort::next_uuid(&UuidV7Id),
                    artifact_id,
                    actor: principal.actor.clone(),
                    event_id: ideapot_application::IdPort::next_event_id(&UuidV7Id),
                    recorded_at: ideapot_application::ClockPort::now_millis(&SystemClock::default()),
                    source: ideapot_application::AcquisitionRequest {
                        source_kind: ideapot_application::SourceKind::LocalFile,
                        uri: argument(args, "--file")?.to_owned(),
                    },
                },
            ).await?;
            #[derive(Serialize)]
            struct Imported { artifact_id: Uuid, artifact_version: u32 }
            println!("{}", serde_json::to_string(&Imported { artifact_id, artifact_version: 1 })?);
        }
        Some("link") => {
            let artifact_id = argument(args, "--artifact")?.parse()?;
            let artifact_version = argument(args, "--version")?.parse()?;
            let topic_id = argument(args, "--topic")?.parse()?;
            let invariant_ids = arguments(args, "--invariant").map(str::parse)
                .collect::<Result<Vec<Uuid>, _>>()?;
            let result = handle_link_artifact(
                &ArtifactLinkPorts {
                    commit: backend.commit.as_ref(), reader: backend.ledger_reader.as_ref(),
                    reads: backend.workbench.as_ref(), ids: &UuidV7Id, clock: &SystemClock::default(),
                },
                &principal,
                ArtifactLinkRequest {
                    command_id: ideapot_application::IdPort::next_uuid(&UuidV7Id),
                    artifact_id, artifact_version, topic_id, invariant_ids,
                },
            ).await?;
            println!("{}", serde_json::to_string(&result)?);
        }
        Some("impacts") => {
            let result = artifact_impacts(
                backend.workbench.as_ref(), &principal,
                argument(args, "--topic")?.parse()?, argument(args, "--invariant")?.parse()?,
            ).await?;
            println!("{}", serde_json::to_string(&result)?);
        }
        _ => return Err("expected: admin artifact import --as <handle> --file <path>; link --as <handle> --artifact <id> --version <n> --topic <id> --invariant <id> (repeatable); impacts --as <handle> --topic <id> --invariant <id>".into()),
    }
    backend.finish().await?;
    Ok(())
}

async fn admin_topic_member(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let action = match args.get(1).map(String::as_str) {
        Some("admit") => ideapot_application::MembershipAction::Admit,
        Some("remove") => ideapot_application::MembershipAction::Remove,
        Some("relate") => ideapot_application::MembershipAction::Relate {
            reason: argument(args, "--reason")?.to_owned(),
        },
        _ => return Err("topic-member action must be admit, remove, or relate".into()),
    };
    let topic_id = argument(args, "--topic")?.parse::<Uuid>()?;
    let actor_id = argument(args, "--actor-id")?.parse::<Uuid>()?;
    let member_handle = argument(args, "--member-handle")?;
    let backend = Backend::open().await?;
    let member_id = backend
        .accounts
        .account_id(member_handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("member account not found")?;
    let result = ideapot_application::handle_membership(
        backend.commit.as_ref(),
        backend.access.clone(),
        &UuidV7Id,
        &SystemClock::default(),
        &admin_principal(actor_id),
        ideapot_application::MembershipRequest {
            command_id: ideapot_application::IdPort::next_uuid(&UuidV7Id),
            topic_id,
            member_id,
            action,
        },
    )
    .await?;
    println!(
        "recorded topic member action for {} in {} ({})",
        result.member_id, result.topic_id, result.event_id
    );
    backend.finish().await?;
    Ok(())
}

async fn admin_account(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let action = args
        .get(1)
        .map(String::as_str)
        .ok_or("account action required")?;
    let handle = argument(args, "--handle")?;
    let password_env = argument(args, "--password-env")?;
    let password = std::env::var(password_env)?;
    let backend = AccountBackend::open().await?;
    let accounts = &backend.accounts;
    match action {
        "create" => {
            let account = accounts
                .create(handle, &password)
                .await
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            println!(
                "{} account {} ({})",
                if account.existing {
                    "existing"
                } else {
                    "created"
                },
                account.handle,
                account.account_id
            );
        }
        "reset" => {
            let account_id = accounts
                .reset_password(handle, &password)
                .await
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            println!("reset password for {handle} ({account_id})");
        }
        _ => return Err("account action must be create or reset".into()),
    }
    backend.finish().await?;
    Ok(())
}

async fn admin_session_limit(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let session_id = argument(args, "--session")?.parse::<Uuid>()?;
    let actor_id = argument(args, "--actor-id")?.parse::<Uuid>()?;
    let new_limit = argument(args, "--limit")?.parse::<u32>()?;
    let command_id = admin_command_id(&format!(
        "session-limit:{session_id}:{new_limit}:{actor_id}"
    ));
    let backend = Backend::open().await?;
    let ids = UuidV7Id;
    let clock = SystemClock::default();
    let principal = admin_principal(actor_id);
    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: backend.commit.as_ref(),
            reader: backend.ai_session.as_ref(),
            ids: &ids,
            clock: &clock,
        },
        &principal,
        ideapot_application::RaiseQuestionLimitRequest {
            session_id,
            new_limit,
            command_id,
        },
    )
    .await?;
    println!("raised session {session_id} question limit to {new_limit}");
    backend.finish().await?;
    Ok(())
}

/// `admin data-processing approve`: one keyed approval per `--topic-id`
/// (`(topic, --provider, --purpose)`), each replacing that key alone. The
/// criteria flags are optional records: without them the approval shows as
/// "no criteria recorded" and permits exactly the same.
async fn admin_approve_data_processing(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let approver_id = argument(args, "--approver-id")?.parse::<Uuid>()?;
    let mut approved_topic_ids = Vec::new();
    for value in arguments(args, "--topic-id") {
        approved_topic_ids.push(value.parse::<Uuid>()?);
    }
    if approved_topic_ids.is_empty() {
        return Err("at least one --topic-id is required".into());
    }
    let provider = argument(args, "--provider")?.to_owned();
    let model_id = argument(args, "--model")?.to_owned();
    let purpose = argument(args, "--purpose")?.to_owned();
    let criteria = ApprovalCriteria {
        training_use_excluded: args
            .iter()
            .any(|arg| arg == "--training-use-excluded")
            .then_some(true),
        abuse_log_retention_accepted: args
            .iter()
            .any(|arg| arg == "--abuse-log-retention-accepted")
            .then_some(true),
        abuse_log_note: optional_argument(args, "--abuse-log-note")?.map(str::to_owned),
        subprocessors_reviewed_on: optional_argument(args, "--subprocessors-reviewed-on")?
            .map(str::to_owned),
    };
    let command_id = Uuid::now_v7();
    let backend = Backend::open().await?;
    let ids = UuidV7Id;
    let clock = SystemClock::default();
    let principal = admin_principal(approver_id);
    approve_data_processing(
        backend.commit.as_ref(),
        &ids,
        &clock,
        &principal,
        ApproveDataProcessing {
            provider,
            model_id,
            purpose,
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id,
            approved_topic_ids,
            criteria,
        },
        command_id,
    )
    .await?;
    println!(
        "approved data processing for {} topic(s)",
        arguments(args, "--topic-id").count()
    );
    backend.finish().await?;
    Ok(())
}

/// `admin data-processing revoke`: withdraws the approval of each
/// `(--topic-id, --provider, --purpose)` key. A key with nothing in force is
/// left as it is.
async fn admin_revoke_data_processing(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let revoker_id = argument(args, "--revoker-id")?.parse::<Uuid>()?;
    let mut topic_ids = Vec::new();
    for value in arguments(args, "--topic-id") {
        topic_ids.push(value.parse::<Uuid>()?);
    }
    if topic_ids.is_empty() {
        return Err("at least one --topic-id is required".into());
    }
    let provider = argument(args, "--provider")?.to_owned();
    let purpose = argument(args, "--purpose")?.to_owned();
    let backend = Backend::open().await?;
    let ids = UuidV7Id;
    let clock = SystemClock::default();
    let principal = admin_principal(revoker_id);
    for topic_id in topic_ids {
        let revoked = revoke_data_processing(
            backend.commit.as_ref(),
            backend.data_processing.as_ref(),
            &ids,
            &clock,
            &principal,
            RevokeDataProcessingApproval {
                topic_id,
                provider: provider.clone(),
                purpose: purpose.clone(),
                revoked_by: revoker_id,
            },
            Uuid::now_v7(),
        )
        .await?;
        if revoked {
            println!("revoked data processing approval for topic {topic_id}");
        } else {
            println!("no data processing approval in force for topic {topic_id}");
        }
    }
    backend.finish().await?;
    Ok(())
}

fn admin_principal(actor_id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: actor_id.to_string(),
        },
    }
}

fn admin_command_id(key: &str) -> Uuid {
    let digest = Sha256::digest(format!("ideapot-admin-v1:{key}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn arguments<'a>(args: &'a [String], name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    args.iter().enumerate().filter_map(move |(index, value)| {
        (value == name)
            .then(|| args.get(index + 1).map(String::as_str))
            .flatten()
    })
}

/// The value of `name` when the flag is present; a flag without a value is an error.
fn optional_argument<'a>(
    args: &'a [String],
    name: &str,
) -> Result<Option<&'a str>, Box<dyn std::error::Error>> {
    if args.iter().any(|arg| arg == name) {
        argument(args, name).map(Some)
    } else {
        Ok(None)
    }
}

fn argument<'a>(args: &'a [String], name: &str) -> Result<&'a str, Box<dyn std::error::Error>> {
    let index = args
        .iter()
        .position(|arg| arg == name)
        .ok_or_else(|| format!("missing {name}"))?;
    args.get(index + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("missing value for {name}").into())
}

async fn database_pool() -> Result<sqlx::PgPool, Box<dyn std::error::Error>> {
    // Every PostgreSQL path (including `migrate`, which builds no store) refuses
    // an invalid command-guard setting before it connects.
    ideapot_adapters::pg::topic_store::validate_command_guard_connections_env()?;
    let database_url = std::env::var("DATABASE_URL")?;
    Ok(sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await?)
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedFixture {
    schema_version: u32,
    accounts: Vec<SeedAccount>,
    topics: Vec<SeedTopic>,
    data_processing: SeedDataProcessing,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedAccount {
    handle: String,
    password_env: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedTopic {
    key: String,
    owner: String,
    title: String,
    purpose: String,
    members: Vec<String>,
    related: Vec<SeedRelatedMember>,
    #[serde(default)]
    materials: Vec<SeedMaterial>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedMaterial {
    key: String,
    registrant: String,
    title: String,
    audience: String,
    body_file: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedRelatedMember {
    handle: String,
    reason: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedDataProcessing {
    provider: String,
    model_id: String,
    purpose: String,
    store_responses: bool,
    hosted_tools: Vec<String>,
    approver: String,
    approved_topics: Vec<String>,
}

#[derive(Debug, Serialize)]
struct SeedOutput {
    schema_version: u32,
    people: Vec<SeedPersonResult>,
    topics: Vec<SeedTopicResult>,
    data_processing: SeedApprovalResult,
}

#[derive(Debug, Serialize)]
struct SeedPersonResult {
    handle: String,
    account_id: Uuid,
}

#[derive(Debug, Serialize)]
struct SeedTopicResult {
    key: String,
    topic_id: Uuid,
    title: ideapot_application::ContentRef,
    purpose: ideapot_application::ContentRef,
    version: u64,
    cursor: String,
    members: Vec<Uuid>,
    related: Vec<Uuid>,
    materials: Vec<SeedMaterialResult>,
}

#[derive(Debug, Serialize)]
struct SeedMaterialResult {
    key: String,
    material_id: Uuid,
    cursor: String,
}

#[derive(Debug, Serialize)]
struct SeedApprovalResult {
    approver_id: Uuid,
    approved_topic_ids: Vec<Uuid>,
    provider: String,
    model_id: String,
    purpose: String,
    store_responses: bool,
    hosted_tools: Vec<String>,
}

async fn seed(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    // `IDEAPOT_INPUT_BUDGET_PATH`: a bad file stops the command, never a silent fallback.
    ideapot_adapters::input_budget_file::install_from_env()?;
    let path = argument(args, "--fixture")?;
    if !args.iter().any(|arg| arg == "--json") {
        return Err("seed requires --json".into());
    }
    let fixture: SeedFixture = serde_json::from_slice(&tokio::fs::read(path).await?)?;
    if fixture.schema_version != 4 {
        return Err(format!(
            "unsupported fixture schema_version {} (expected 4)",
            fixture.schema_version
        )
        .into());
    }
    if fixture.accounts.len() < 2 || fixture.topics.is_empty() {
        return Err("fixture must contain at least two accounts and one topic".into());
    }
    if fixture.data_processing.store_responses || !fixture.data_processing.hosted_tools.is_empty() {
        return Err("fixture approval must disable response storage and hosted tools".into());
    }
    let fixture_directory = std::path::Path::new(path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let account_handles: std::collections::HashSet<&str> = fixture
        .accounts
        .iter()
        .map(|account| account.handle.as_str())
        .collect();
    let mut material_bodies = Vec::with_capacity(fixture.topics.len());
    for topic in &fixture.topics {
        let mut keys = std::collections::HashSet::new();
        let mut bodies = Vec::with_capacity(topic.materials.len());
        for material in &topic.materials {
            let context = format!("topic '{}' material '{}'", topic.key, material.key);
            if material.key.is_empty() || !keys.insert(material.key.as_str()) {
                return Err(format!("{context}: empty or duplicate material key").into());
            }
            if !account_handles.contains(material.registrant.as_str()) {
                return Err(
                    format!("{context}: unknown registrant '{}'", material.registrant).into(),
                );
            }
            if material.registrant != topic.owner && !topic.members.contains(&material.registrant) {
                return Err(format!(
                    "{context}: registrant '{}' must be the topic owner or a listed member",
                    material.registrant
                )
                .into());
            }
            let body_path = fixture_directory.join(&material.body_file);
            let filename = body_path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("{context}: body_file has no UTF-8 filename"))?
                .to_owned();
            let body = tokio::fs::read_to_string(&body_path)
                .await
                .map_err(|error| format!("{context}: cannot read body_file: {error}"))?;
            bodies.push((filename, body));
        }
        material_bodies.push(bodies);
    }

    let backend = Backend::open().await?;
    let accounts = &backend.accounts;
    let mut account_ids = std::collections::HashMap::new();
    let mut people = Vec::with_capacity(fixture.accounts.len());
    for person in &fixture.accounts {
        if account_ids.contains_key(&person.handle) {
            return Err(format!("duplicate fixture account handle '{}'", person.handle).into());
        }
        let password = std::env::var(&person.password_env).map_err(|_| {
            format!(
                "required password environment variable '{}' is unset",
                person.password_env
            )
        })?;
        let account = accounts
            .create(&person.handle, &password)
            .await
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        eprintln!(
            "seed account {}: {}",
            person.handle,
            if account.existing {
                "existing"
            } else {
                "created"
            }
        );
        account_ids.insert(person.handle.clone(), account.account_id);
        people.push(SeedPersonResult {
            handle: account.handle,
            account_id: account.account_id,
        });
    }

    let commit = backend.commit.as_ref();
    let ids = ideapot_adapters::determinism::UuidV7Id;
    let clock = ideapot_adapters::determinism::SystemClock::default();
    let mut topics = Vec::with_capacity(fixture.topics.len());
    let mut command_keys = std::collections::HashSet::new();
    for (topic, bodies) in fixture.topics.iter().zip(material_bodies) {
        if topic.key.is_empty() || !command_keys.insert(topic.key.as_str()) {
            return Err(format!("empty or duplicate fixture topic key '{}'", topic.key).into());
        }
        let account_id = account_ids.get(&topic.owner).ok_or_else(|| {
            format!(
                "topic '{}' references unknown owner '{}'",
                topic.key, topic.owner
            )
        })?;
        let principal = Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: account_id.to_string(),
            },
        };
        let result = handle_open_topic(
            commit,
            &ids,
            &clock,
            &principal,
            OpenTopicRequest {
                command_id: stable_command_id(&topic.key),
                title: topic.title.clone(),
                purpose: topic.purpose.clone(),
            },
        )
        .await?;
        let mut topic_members = vec![*account_id];
        let mut unique_members = std::collections::HashSet::new();
        unique_members.insert(topic.owner.as_str());
        for handle in &topic.members {
            if !unique_members.insert(handle.as_str()) {
                return Err(format!("topic '{}' repeats member '{}'", topic.key, handle).into());
            }
            let member_id = *account_ids.get(handle).ok_or_else(|| {
                format!(
                    "topic '{}' references unknown member '{}'",
                    topic.key, handle
                )
            })?;
            ideapot_application::handle_membership(
                commit,
                backend.access.clone(),
                &ids,
                &clock,
                &principal,
                ideapot_application::MembershipRequest {
                    command_id: stable_command_id(&format!("{}:admit:{handle}", topic.key)),
                    topic_id: result.topic_id,
                    member_id,
                    action: ideapot_application::MembershipAction::Admit,
                },
            )
            .await?;
            topic_members.push(member_id);
        }
        let topic_member_handles: std::collections::HashSet<&str> =
            std::iter::once(topic.owner.as_str())
                .chain(topic.members.iter().map(String::as_str))
                .collect();
        let mut related_ids = Vec::with_capacity(topic.related.len());
        let mut related_handles = std::collections::HashSet::new();
        for related in &topic.related {
            if !related_handles.insert(related.handle.as_str()) {
                return Err(format!(
                    "topic '{}' repeats related member '{}'",
                    topic.key, related.handle
                )
                .into());
            }
            if !topic_member_handles.contains(related.handle.as_str()) {
                return Err(format!(
                    "related member '{}' must also be in topic members",
                    related.handle
                )
                .into());
            }
            let member_id = *account_ids.get(&related.handle).ok_or_else(|| {
                format!(
                    "topic '{}' references unknown related member '{}'",
                    topic.key, related.handle
                )
            })?;
            ideapot_application::handle_membership(
                commit,
                backend.access.clone(),
                &ids,
                &clock,
                &principal,
                ideapot_application::MembershipRequest {
                    command_id: stable_command_id(&format!(
                        "{}:relate:{}",
                        topic.key, related.handle
                    )),
                    topic_id: result.topic_id,
                    member_id,
                    action: ideapot_application::MembershipAction::Relate {
                        reason: related.reason.clone(),
                    },
                },
            )
            .await?;
            related_ids.push(member_id);
        }
        let mut materials = Vec::with_capacity(topic.materials.len());
        for (material, (filename, body)) in topic.materials.iter().zip(bodies) {
            let registrant_id = account_ids[&material.registrant];
            let blobs = ideapot_adapters::blob_backend::blob_store_from_env().await?;
            let registered = ideapot_application::services::workbench::handle_workbench(
                ideapot_application::WorkbenchCommandPorts {
                    commit,
                    reads: backend.workbench.clone(),
                    access: backend.access.clone(),
                    blobs: blobs.as_ref(),
                    content_store: backend.content.as_ref(),
                    extraction: &ideapot_adapters::extraction::DocumentExtractor::new(
                        ideapot_application::input_budget::input_budget(),
                    ),
                    ids: &ids,
                    clock: &clock,
                },
                &admin_principal(registrant_id),
                ideapot_wire::WorkbenchCommandWire {
                    command_id: stable_command_id(&format!(
                        "{}:material:{}",
                        topic.key, material.key
                    )),
                    topic_id: result.topic_id,
                    action: ideapot_wire::WorkbenchActionWire::RegisterMaterial {
                        filename,
                        title: material.title.clone(),
                        body,
                        audience: material.audience.clone(),
                        original_location: None,
                        source_revision: None,
                        authored_at_micros: None,
                        attachment: None,
                        interpretation: None,
                        position: None,
                        offline: None,
                    },
                },
            )
            .await
            .map_err(|error| {
                format!("topic '{}' material '{}': {error}", topic.key, material.key)
            })?;
            materials.push(SeedMaterialResult {
                key: material.key.clone(),
                material_id: registered.target_id,
                cursor: registered.cursor,
            });
        }
        topics.push(SeedTopicResult {
            key: topic.key.clone(),
            topic_id: result.topic_id,
            title: result.title,
            purpose: result.purpose,
            version: result.version,
            cursor: result.cursor,
            members: topic_members,
            related: related_ids,
            materials,
        });
    }
    let approver_id = *account_ids
        .get(&fixture.data_processing.approver)
        .ok_or_else(|| {
            format!(
                "approval references unknown approver '{}'",
                fixture.data_processing.approver
            )
        })?;
    let topic_ids = fixture
        .data_processing
        .approved_topics
        .iter()
        .map(|key| {
            topics
                .iter()
                .find(|topic| &topic.key == key)
                .map(|topic| topic.topic_id)
                .ok_or_else(|| format!("approval references unknown topic '{key}'"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if topic_ids.is_empty() {
        return Err("fixture approval must include at least one topic".into());
    }
    let approval_principal = admin_principal(approver_id);
    let approval_command = ApproveDataProcessing {
        provider: fixture.data_processing.provider.clone(),
        model_id: fixture.data_processing.model_id.clone(),
        purpose: fixture.data_processing.purpose.clone(),
        store_responses: fixture.data_processing.store_responses,
        hosted_tools: fixture.data_processing.hosted_tools.clone(),
        approver_id,
        approved_topic_ids: topic_ids.clone(),
        criteria: Default::default(),
    };
    let approval_command_id = stable_command_id(&serde_json::to_string(&approval_command)?);
    approve_data_processing(
        commit,
        &ids,
        &clock,
        &approval_principal,
        approval_command,
        approval_command_id,
    )
    .await?;
    let data_processing = SeedApprovalResult {
        approver_id,
        approved_topic_ids: topic_ids,
        provider: fixture.data_processing.provider,
        model_id: fixture.data_processing.model_id,
        purpose: fixture.data_processing.purpose,
        store_responses: fixture.data_processing.store_responses,
        hosted_tools: fixture.data_processing.hosted_tools,
    };
    backend.finish().await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&SeedOutput {
            schema_version: 4,
            people,
            topics,
            data_processing,
        })?
    );
    Ok(())
}

fn stable_command_id(key: &str) -> Uuid {
    let mut digest = Sha256::digest(format!("ideapot-seed-v1:{key}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    digest.fill(0);
    Uuid::from_bytes(bytes)
}

#[cfg(test)]
mod db_state_tests {
    use super::embedded_state_line;

    #[test]
    fn embedded_state_reports_the_highest_migration_and_event_schema() {
        let line = embedded_state_line().unwrap_or_else(|error| panic!("{error}"));
        let max = ideapot_adapters::pg::migrate::embedded_migrations_max();
        let count = ideapot_adapters::pg::migrate::embedded_migrations_count();
        assert!(!line.contains('\n'));
        assert_eq!(
            line,
            format!(
                r#"{{"migrations_embedded_max":{max},"event_schema_supported_max":{}}}"#,
                ideapot_adapters::ledger_codec::SUPPORTED_EVENT_SCHEMA_VERSION_MAX
            )
        );
        // Migrations are numbered 0001.. without gaps, so the highest equals the count.
        assert_eq!(usize::try_from(max).ok(), Some(count));
    }
}
