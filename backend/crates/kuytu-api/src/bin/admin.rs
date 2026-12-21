//! `kuytu-admin` — the operator commands that cannot go through the HTTP API (ADR-069).
//!
//! Replaces `python -m app.cli`. The two bootstrap commands are load-bearing for the automated
//! suites (`docker compose --profile test run --rm test-admin` and `scripts/run-tests.sh`), and
//! `create-service-account` is the only way to mint a machine credential — the API deliberately
//! cannot.
//!
//! ```text
//! kuytu-admin create-admin --email … --username … --password … [--role admin|moderator]
//! kuytu-admin purge-e2e-data [--prefix e2e_] [--keep-email …] [--include-outbox]
//!                                [--target-id N] [--dry-run | --yes]
//! kuytu-admin verify-moderation-cases [--fix]
//! kuytu-admin create-service-account --name … --scopes a,b [--label …] [--expires-in-days N]
//! kuytu-admin update-service-account --name … --scopes a,b
//! kuytu-admin rotate-service-key --name … [--label …]
//! kuytu-admin revoke-service-key --prefix svc_…
//! kuytu-admin list-service-accounts
//! ```
//!
//! Exit codes: 0 success, 2 invalid input, 3 database failure.

use std::collections::{HashMap, HashSet};
use std::process::ExitCode;

use kuytu_api::repo::user as user_repo;
use kuytu_api::service::maintenance::{self, PurgeOptions};
use kuytu_api::service::service_accounts;
use kuytu_api::service::validation;
use kuytu_core::config::Config;
use kuytu_core::{crypto, db};

/// The staff roles the bootstrap command may assign; ordinary roles come from the API.
const ALLOWED_ROLES: [&str; 2] = ["moderator", "admin"];

/// Flags that take no value.
const SWITCHES: [&str; 6] = ["yes", "dry-run", "include-outbox", "fix", "help", "list"];

const USAGE: &str = "\
usage: kuytu-admin <command> [options]

  create-admin --email E --username U --password P [--role admin|moderator]
  migrate
  purge-e2e-data [--prefix e2e_] [--keep-email E]... [--include-outbox]
                 [--target-id N]... [--dry-run | --yes]
  verify-moderation-cases [--fix]
  create-service-account --name N --scopes a,b [--label L] [--expires-in-days D]
  update-service-account --name N --scopes a,b
  rotate-service-key --name N [--label L]
  revoke-service-key --prefix P
  list-service-accounts

Exit codes: 0 success, 2 invalid input, 3 database failure.";

/// A failure that carries the process exit code the Python CLI used.
#[derive(Debug)]
struct Failure {
    message: String,
    bad_input: bool,
}

impl Failure {
    /// Invalid input (exit 2).
    fn input(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            bad_input: true,
        }
    }

    /// A database or infrastructure failure (exit 3).
    fn runtime(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            bad_input: false,
        }
    }
}

/// `--name value` pairs plus valueless switches.
struct Args {
    command: String,
    values: HashMap<String, Vec<String>>,
    flags: HashSet<String>,
}

impl Args {
    fn parse(argv: &[String]) -> Result<Self, Failure> {
        let mut iterator = argv.iter();
        let command = iterator
            .next()
            .ok_or_else(|| Failure::input(USAGE))?
            .clone();
        let mut values: HashMap<String, Vec<String>> = HashMap::new();
        let mut flags: HashSet<String> = HashSet::new();

        while let Some(argument) = iterator.next() {
            let Some(name) = argument.strip_prefix("--") else {
                return Err(Failure::input(format!(
                    "unexpected argument {argument:?}\n\n{USAGE}"
                )));
            };
            let (name, inline) = match name.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (name, None),
            };
            if SWITCHES.contains(&name) {
                flags.insert(name.to_owned());
                continue;
            }
            let value = match inline {
                Some(value) => value,
                None => iterator
                    .next()
                    .ok_or_else(|| Failure::input(format!("--{name} needs a value")))?
                    .clone(),
            };
            values.entry(name.to_owned()).or_default().push(value);
        }

        Ok(Self {
            command,
            values,
            flags,
        })
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|values| values.first())
            .map(String::as_str)
    }

    fn required(&self, name: &str) -> Result<&str, Failure> {
        self.value(name)
            .ok_or_else(|| Failure::input(format!("--{name} is required")))
    }

    fn values_of(&self, name: &str) -> Vec<String> {
        self.values.get(name).cloned().unwrap_or_default()
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();

    if argv.is_empty() || argv.iter().any(|argument| argument == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }

    match run(&argv).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("error: {}", failure.message);
            ExitCode::from(if failure.bad_input { 2 } else { 3 })
        }
    }
}

/// Dispatch one command.
async fn run(argv: &[String]) -> Result<(), Failure> {
    let args = Args::parse(argv)?;

    // `Config::from_env` is the project's single parser, so the CLI uses it too instead of a
    // second set of rules. Compose passes the same `.env` to every service, including this one.
    let config = Config::from_env().map_err(|error| Failure::runtime(error.to_string()))?;
    let pool = db::connect(&config)
        .await
        .map_err(|error| Failure::runtime(format!("database error: {error}")))?;

    match args.command.as_str() {
        "create-admin" => create_admin(&pool, &args).await,
        "migrate" => migrate(&pool, &args).await,
        "purge-e2e-data" => purge(&pool, &args).await,
        "verify-moderation-cases" => verify_cases(&pool, &args).await,
        "create-service-account" => create_service_account(&pool, &args).await,
        "update-service-account" => update_service_account(&pool, &args).await,
        "rotate-service-key" => rotate_service_key(&pool, &args).await,
        "revoke-service-key" => revoke_service_key(&pool, &args).await,
        "list-service-accounts" => list_service_accounts(&pool).await,
        other => Err(Failure::input(format!(
            "unknown command {other:?}\n\n{USAGE}"
        ))),
    }
}

/// Create or promote the first staff account. An existing account keeps its password.
async fn create_admin(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let email = args.required("email")?.trim().to_lowercase();
    let username = args.required("username")?.trim().to_owned();
    let password = args.required("password")?;
    let role = args.value("role").unwrap_or("admin");

    if !ALLOWED_ROLES.contains(&role) {
        return Err(Failure::input(format!(
            "role must be one of {}",
            ALLOWED_ROLES.join(", ")
        )));
    }
    validation::validate_password_strength(password).map_err(Failure::input)?;

    let database_error = |error: sqlx::Error| Failure::runtime(format!("database error: {error}"));
    let existing = user_repo::get_by_email(pool, &email)
        .await
        .map_err(database_error)?;

    if let Some(existing) = existing {
        if existing.role != role {
            user_repo::set_role(pool, existing.id, role)
                .await
                .map_err(database_error)?;
        }
        println!(
            "updated: {} <{}> role={}",
            existing.username, existing.email, role
        );
        return Ok(());
    }

    if user_repo::username_exists(pool, &username)
        .await
        .map_err(database_error)?
    {
        return Err(Failure::input(
            "username is already taken by another account",
        ));
    }

    let hash =
        crypto::hash_password(password).map_err(|error| Failure::runtime(error.to_string()))?;
    user_repo::create_staff(pool, &username, &email, &hash, role)
        .await
        .map_err(database_error)?;

    println!("created: {username} <{email}> role={role}");
    Ok(())
}

/// Apply the embedded schema migrations without starting the API.
///
/// The API also does this on boot when `RUN_MIGRATIONS=1`; this command is for the cutover, for a
/// dedicated migration job, and for an operator who wants the schema applied before any replica
/// starts (`RUN_MIGRATIONS=0` on the servers).
async fn migrate(pool: &sqlx::MySqlPool, _args: &Args) -> Result<(), Failure> {
    kuytu_api::migrate::run(pool)
        .await
        .map_err(|error| Failure::runtime(format!("migration failed: {error}")))?;
    println!(
        "schema is up to date ({} embedded migration(s) recorded in _sqlx_migrations)",
        kuytu_api::migrate::MIGRATIONS.iter().count()
    );
    Ok(())
}

/// Delete the fixture rows the suites wrote.
async fn purge(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let dry_run = args.flag("dry-run");
    if !dry_run && !args.flag("yes") {
        return Err(Failure::input(
            "refusing to delete: pass --dry-run to see what would go, or --yes to delete",
        ));
    }

    let prefix = args.value("prefix").unwrap_or(maintenance::DEFAULT_PREFIX);
    let options = PurgeOptions {
        prefix,
        keep_emails: args.values_of("keep-email"),
        include_outbox: args.flag("include-outbox"),
        target_ids: args
            .values_of("target-id")
            .iter()
            .map(|raw| {
                raw.parse::<i64>().map_err(|_| {
                    Failure::input(format!("--target-id must be a number, got {raw:?}"))
                })
            })
            .collect::<Result<Vec<_>, _>>()?,
    };

    let counts = maintenance::purge_e2e_data(pool, &options, dry_run)
        .await
        .map_err(|error| Failure::runtime(format!("database error: {error}")))?;

    let total: i64 = counts.values().sum();
    let verb = if dry_run { "would delete" } else { "deleted" };
    println!("{verb} {total} row(s) matching {prefix:?}:");
    for (table, count) in &counts {
        if *count != 0 {
            println!("  {table}: {count}");
        }
    }
    if dry_run {
        println!("dry run: the transaction was rolled back, nothing changed");
    }
    Ok(())
}

/// Report (and with `--fix`, repair) case-table drift.
async fn verify_cases(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let counts = maintenance::case_drift(pool)
        .await
        .map_err(|error| Failure::runtime(format!("database error: {error}")))?;
    let changed = if args.flag("fix") {
        Some(
            maintenance::repair_cases(pool)
                .await
                .map_err(|error| Failure::runtime(format!("database error: {error}")))?,
        )
    } else {
        None
    };

    let total: i64 = counts.values().sum();
    println!("moderation_cases problems: {total} row(s)");
    for (bucket, count) in &counts {
        if *count != 0 {
            println!("  {bucket}: {count}");
        }
    }
    if total == 0 {
        println!("every case has a row and every row has a case");
    }
    match changed {
        Some(changed) => println!("repaired {} row(s)", changed.values().sum::<i64>()),
        None => println!("read-only: pass --fix to reconcile"),
    }
    Ok(())
}

/// Print a minted key — the secret appears here once and is never logged.
fn print_minted(minted: &service_accounts::MintedKey) {
    let verb = if minted.created { "created" } else { "rotated" };
    println!(
        "service account: {} (id {}) scopes={} - {verb}",
        minted.name,
        minted.account_id,
        minted.scopes.join(",")
    );
    let expires = minted
        .expires_at
        .map(|stamp| stamp.to_string())
        .unwrap_or_else(|| "never".to_owned());
    println!(
        "service key prefix={} label={} expires={expires}",
        minted.prefix,
        minted.label.as_deref().unwrap_or("-")
    );
    println!("secret (shown once, store it now): {}", minted.secret);
}

/// Create an account (idempotent) and mint a key.
async fn create_service_account(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let expires_in_days = args
        .value("expires-in-days")
        .map(|raw| {
            raw.parse::<i64>().map_err(|_| {
                Failure::input(format!("--expires-in-days must be a number, got {raw:?}"))
            })
        })
        .transpose()?;
    let minted = service_accounts::create(
        pool,
        args.required("name")?,
        args.required("scopes")?,
        args.value("label"),
        expires_in_days,
    )
    .await
    .map_err(Failure::input)?;
    print_minted(&minted);
    Ok(())
}

/// Replace an existing account's scopes.
async fn update_service_account(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let (name, scopes) =
        service_accounts::update_scopes(pool, args.required("name")?, args.required("scopes")?)
            .await
            .map_err(Failure::input)?;
    println!("updated: {name} scopes={}", scopes.join(","));
    Ok(())
}

/// Mint another key for an existing account.
async fn rotate_service_key(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let minted = service_accounts::rotate(pool, args.required("name")?, args.value("label"))
        .await
        .map_err(Failure::input)?;
    print_minted(&minted);
    Ok(())
}

/// Revoke one key by prefix.
async fn revoke_service_key(pool: &sqlx::MySqlPool, args: &Args) -> Result<(), Failure> {
    let prefix = args.required("prefix")?;
    match service_accounts::revoke(pool, prefix)
        .await
        .map_err(Failure::input)?
    {
        Some((prefix, revoked_at)) => {
            println!(
                "revoked: {prefix} at {}",
                revoked_at.unwrap_or_else(|| "already revoked".to_owned())
            );
            Ok(())
        }
        None => Err(Failure::input(format!(
            "no service key with prefix {prefix}"
        ))),
    }
}

/// List every account with its key prefixes — never a secret.
async fn list_service_accounts(pool: &sqlx::MySqlPool) -> Result<(), Failure> {
    let accounts = service_accounts::list(pool)
        .await
        .map_err(Failure::runtime)?;
    if accounts.is_empty() {
        println!("no service accounts");
        return Ok(());
    }
    for account in accounts {
        println!("{} scopes={}", account.name, account.scopes.join(","));
        for key in account.keys {
            let state = match key.revoked_at {
                Some(stamp) => format!("revoked {stamp}"),
                None => "active".to_owned(),
            };
            let last_used = key
                .last_used_at
                .map(|stamp| stamp.to_string())
                .unwrap_or_else(|| "never".to_owned());
            println!("  {} last_used={last_used} {state}", key.key_prefix);
        }
    }
    Ok(())
}
