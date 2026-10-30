use ideapot_adapters::auth::AccountStore;
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
use ideapot_adapters::pg::topic_store::PgTopicStore;
use ideapot_application::ports::{
    AccessReadPort, AiSessionReadPort, CommitPort, WorkbenchReadPort,
};
use ideapot_application::{
    approve_data_processing, handle_open_topic, raise_question_limit, ApproveDataProcessing,
    OpenTopicRequest, Principal,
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
        Some("admin") => admin(&args[2..]).await,
        Some("seed") => seed(&args[2..]).await,
        Some("blob-bucket") => blob_bucket(&args[2..]).await,
        Some(cmd) => {
            eprintln!("ideapot-cli: unknown subcommand '{cmd}'");
            eprintln!("Available: admin account|session-limit|topic-member|data-processing|workbench|artifact · blob-bucket create · migrate · seed");
            std::process::exit(1);
        }
        None => {
            eprintln!("ideapot-cli: subcommand required");
            eprintln!("Available: admin account|session-limit|topic-member|data-processing|workbench|artifact · blob-bucket create · migrate · seed");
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
    access: Arc<dyn AccessReadPort>,
    workbench: Arc<dyn WorkbenchReadPort>,
    ai_session: Arc<dyn AiSessionReadPort>,
    ledger_reader: Arc<dyn ideapot_application::ports::LedgerReaderPort>,
    ledger_writer: Arc<dyn ideapot_application::ports::LedgerWriterPort>,
    pg_pool: Option<sqlx::PgPool>,
}

impl Backend {
    async fn open() -> Result<Self, Box<dyn std::error::Error>> {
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
                ledger_reader: Arc::new(ideapot_adapters::turso::TursoLedger::new(&commit)),
                ledger_writer: Arc::new(ideapot_adapters::turso::TursoLedgerWriter::new(&commit)),
                commit: Arc::new(commit),
                access: store.clone(),
                workbench: store.clone(),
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
                access: store.clone(),
                workbench: store.clone(),
                ledger_reader: Arc::new(ideapot_adapters::pg::ledger::PgLedgerReader::new(
                    pool.clone(),
                )),
                ledger_writer: Arc::new(ideapot_adapters::pg::ledger::PgLedgerWriter::new(
                    pool.clone(),
                )),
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
        Some("data-processing") if args.get(1).map(String::as_str) == Some("approve") => {
            admin_approve_data_processing(args).await
        }
        _ => Err("expected: admin account create|reset, admin session-limit, admin topic-member admit|remove|relate, admin workbench --as <handle> --command <file>, admin artifact import|link|impacts, or admin data-processing approve".into()),
    }
}

async fn admin_workbench(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let handle = argument(args, "--as")?;
    let path = argument(args, "--command")?;
    let request: ideapot_wire::WorkbenchCommandWire =
        serde_json::from_slice(&tokio::fs::read(path).await?)
            .map_err(|_| "workbench request failed")?;
    let backend = Backend::open().await?;
    let principal_id = backend
        .accounts
        .account_id(handle)
        .await
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .ok_or("workbench request failed")?;
    let blobs = ideapot_adapters::blob_backend::blob_store_from_env().await?;
    let result = ideapot_application::services::workbench::handle_workbench(
        backend.commit.as_ref(),
        backend.workbench.clone(),
        backend.access.clone(),
        blobs.as_ref(),
        backend.content.as_ref(),
        &ideapot_adapters::extraction::DocumentExtractor::new(
            ideapot_application::input_budget::input_budget(),
        ),
        &UuidV7Id,
        &SystemClock::default(),
        &admin_principal(principal_id),
        request,
    )
    .await
    .map_err(|_| "workbench request failed")?;
    println!("{}", serde_json::to_string(&result)?);
    backend.finish().await?;
    Ok(())
}

/// Trusted CLI-only artifact administration; topic operations still authorize membership.
async fn admin_artifact(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use ideapot_application::services::artifact_handler::{
        artifact_impacts, handle_import_artifact, handle_link_artifact, ArtifactCommandInput,
        ArtifactLinkRequest,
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
                backend.commit.as_ref(), backend.ledger_reader.as_ref(),
                backend.workbench.as_ref(), &UuidV7Id, &SystemClock::default(), &principal,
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
        backend.commit.as_ref(),
        backend.ai_session.as_ref(),
        &ids,
        &clock,
        &principal,
        session_id,
        new_limit,
        command_id,
    )
    .await?;
    println!("raised session {session_id} question limit to {new_limit}");
    backend.finish().await?;
    Ok(())
}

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
                commit,
                backend.workbench.clone(),
                backend.access.clone(),
                blobs.as_ref(),
                backend.content.as_ref(),
                &ideapot_adapters::extraction::DocumentExtractor::new(
                    ideapot_application::input_budget::input_budget(),
                ),
                &ids,
                &clock,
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
