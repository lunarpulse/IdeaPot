use ideapot_application::{handle_open_topic, OpenTopicRequest, Principal};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    sha2::{Digest, Sha256},
    Uuid,
};
use serde::{Deserialize, Serialize};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("migrate") => migrate().await,
        Some("admin") => admin(&args[2..]).await,
        Some("seed") => seed(&args[2..]).await,
        Some(cmd) => {
            eprintln!("ideapot-cli: unknown subcommand '{cmd}'");
            eprintln!("Available: admin account · migrate · seed");
            std::process::exit(1);
        }
        None => {
            eprintln!("ideapot-cli: subcommand required");
            eprintln!("Available: admin account · migrate · seed");
            std::process::exit(1);
        }
    };
    if let Err(error) = result {
        eprintln!("ideapot-cli: {error}");
        std::process::exit(1);
    }
}

async fn migrate() -> Result<(), Box<dyn std::error::Error>> {
    let pool = database_pool().await?;
    ideapot_adapters::pg::migrate::migrate(&pool).await?;
    pool.close().await;
    Ok(())
}

async fn admin(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.first().map(String::as_str) != Some("account") {
        return Err(
            "expected: admin account create|reset --handle <handle> --password-env <name>".into(),
        );
    }
    let action = args
        .get(1)
        .map(String::as_str)
        .ok_or("account action required")?;
    let handle = argument(args, "--handle")?;
    let password_env = argument(args, "--password-env")?;
    let password = std::env::var(password_env)?;
    let pool = database_pool().await?;
    let accounts = ideapot_adapters::pg::accounts::PgAccounts::new(pool.clone());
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
    pool.close().await;
    Ok(())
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
}

#[derive(Debug, Serialize)]
struct SeedOutput {
    schema_version: u32,
    people: Vec<SeedPersonResult>,
    topics: Vec<SeedTopicResult>,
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
}

async fn seed(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let path = argument(args, "--fixture")?;
    if !args.iter().any(|arg| arg == "--json") {
        return Err("seed requires --json".into());
    }
    let fixture: SeedFixture = serde_json::from_slice(&tokio::fs::read(path).await?)?;
    if fixture.schema_version != 1 {
        return Err(format!(
            "unsupported fixture schema_version {}",
            fixture.schema_version
        )
        .into());
    }
    if fixture.accounts.is_empty() || fixture.topics.is_empty() {
        return Err("fixture must contain accounts and topics".into());
    }

    let pool = database_pool().await?;
    let accounts = ideapot_adapters::pg::accounts::PgAccounts::new(pool.clone());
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

    let store = ideapot_adapters::pg::topic_store::PgTopicStore::from_env(pool.clone())?;
    let ids = ideapot_adapters::determinism::UuidV7Id::default();
    let clock = ideapot_adapters::determinism::SystemClock::default();
    let mut topics = Vec::with_capacity(fixture.topics.len());
    let mut command_keys = std::collections::HashSet::new();
    for topic in &fixture.topics {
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
            &store,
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
        topics.push(SeedTopicResult {
            key: topic.key.clone(),
            topic_id: result.topic_id,
            title: result.title,
            purpose: result.purpose,
            version: result.version,
            cursor: result.cursor,
        });
    }
    pool.close().await;
    println!(
        "{}",
        serde_json::to_string_pretty(&SeedOutput {
            schema_version: 1,
            people,
            topics,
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
