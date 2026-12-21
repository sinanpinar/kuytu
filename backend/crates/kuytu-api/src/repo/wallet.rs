//! The wallet and the append-only coin ledger.
//!
//! **One function moves coins.** [`apply_in_tx`] is the only writer of `user_wallets.balance` and
//! `coin_transactions`, and it does four things inside the caller's transaction:
//!
//! 1. returns the existing ledger row when the idempotency key was already used (no coins move),
//! 2. locks the wallet row with `SELECT … FOR UPDATE`, so two concurrent debits cannot both read the
//!    same balance,
//! 3. refuses to produce a negative balance,
//! 4. appends a ledger row carrying `balance_after`.
//!
//! [`apply`] wraps it in a transaction of its own for a movement that has nothing else to write.
//! A feature that must record more than the ledger row (an unlock, a tip, an earning) calls
//! `apply_in_tx` and commits once, so the charge and the thing it paid for can never disagree.
//! Nothing else touches the balance column.
//!
//! **Inside a money transaction, every read that decides whether to write is a locking read**
//! (`FOR UPDATE`). MySQL's REPEATABLE READ snapshot is fixed by the transaction's first plain
//! `SELECT`, so a row a parallel request committed while this one waited for the wallet lock stays
//! invisible to a plain read — the trap behind three of four parallel unlocks failing (ADR-097).

use sqlx::{MySql, MySqlPool, QueryBuilder, Transaction};

use crate::model::money::{EarningRow, PayoutRow, TipRow, TransactionRow, UnlockRow, WalletRow};

/// The fields of one balance change.
#[derive(Debug)]
pub struct LedgerEntry<'a> {
    pub user_id: i64,
    /// Signed: positive credits, negative debits.
    pub amount: i64,
    pub kind: &'a str,
    pub idempotency_key: &'a str,
    pub reference_type: Option<&'a str>,
    pub reference_id: Option<i64>,
}

/// What [`apply`] did.
#[derive(Debug)]
pub enum Applied {
    /// The row was created and the balance moved.
    Created(TransactionRow),
    /// The idempotency key was already used; the existing row is returned unchanged.
    Replayed(TransactionRow),
}

/// The wallet is too small for this debit.
#[derive(Debug, Clone, Copy)]
pub struct Insufficient {
    pub available: i64,
    pub required: i64,
}

/// Apply a signed balance change exactly once, in a transaction of its own.
pub async fn apply(
    pool: &MySqlPool,
    entry: &LedgerEntry<'_>,
) -> sqlx::Result<Result<Applied, Insufficient>> {
    let mut tx = pool.begin().await?;
    let applied = apply_in_tx(&mut tx, entry).await?;
    match applied {
        Ok(Applied::Created(_)) => tx.commit().await?,
        // Neither refusal writes anything, so closing the transaction is all that is left.
        _ => tx.rollback().await?,
    }
    Ok(applied)
}

/// Apply a signed balance change exactly once, inside the caller's transaction.
///
/// The caller commits. On [`Applied::Replayed`] and on [`Insufficient`] nothing was written except
/// the `INSERT IGNORE` that creates an empty wallet row, so a caller that rolls back afterwards is
/// left exactly where it started.
pub async fn apply_in_tx(
    tx: &mut Transaction<'_, MySql>,
    entry: &LedgerEntry<'_>,
) -> sqlx::Result<Result<Applied, Insufficient>> {
    if let Some(existing) = transaction_by_key(tx, entry.idempotency_key).await? {
        return Ok(Ok(Applied::Replayed(existing)));
    }

    // The wallet row is created on first use. `ON DUPLICATE KEY UPDATE` matters, not
    // `INSERT IGNORE`: on an existing row the former takes an **exclusive** lock (which is the lock
    // this function wants anyway), while the latter takes a shared one and two concurrent requests
    // then deadlock upgrading it to exclusive (1213, measured on four parallel unlocks).
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO user_wallets (user_id, balance, version, created_at, updated_at) \
         VALUES (?, 0, 0, ?, ?) ON DUPLICATE KEY UPDATE user_id = user_id",
    )
    .bind(entry.user_id)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;

    let balance: i64 =
        sqlx::query_scalar("SELECT balance FROM user_wallets WHERE user_id = ? FOR UPDATE")
            .bind(entry.user_id)
            .fetch_one(&mut **tx)
            .await?;

    // Every idempotency key belongs to the account it moves (`purchase:{user}:…`,
    // `unlock:{user}:{chapter}`, `tip_credit:{tip}`), and the wallet row lock above serialises every
    // money write of one account. Re-reading the key *with a lock* after it is what makes the unique
    // index unreachable: a plain read would still answer from the snapshot the transaction took
    // before it blocked, and the insert would then fail with 1062.
    if let Some(existing) = transaction_by_key_locked(tx, entry.idempotency_key).await? {
        return Ok(Ok(Applied::Replayed(existing)));
    }

    let new_balance = balance + entry.amount;
    if new_balance < 0 {
        return Ok(Err(Insufficient {
            available: balance,
            required: entry.amount.abs(),
        }));
    }

    sqlx::query(
        "UPDATE user_wallets SET balance = ?, version = version + 1, updated_at = ? \
         WHERE user_id = ?",
    )
    .bind(new_balance)
    .bind(now)
    .bind(entry.user_id)
    .execute(&mut **tx)
    .await?;

    let inserted = sqlx::query(
        "INSERT INTO coin_transactions (user_id, amount, balance_after, type, reference_type, \
         reference_id, idempotency_key, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(entry.user_id)
    .bind(entry.amount)
    .bind(new_balance)
    .bind(entry.kind)
    .bind(entry.reference_type)
    .bind(entry.reference_id)
    .bind(entry.idempotency_key)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;

    let id = inserted.last_insert_id() as i64;
    let row = transaction_by_id(tx, id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;
    Ok(Ok(Applied::Created(row)))
}

/// True when the driver refused a write because a unique index already held the value.
fn is_duplicate_key(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|database| database.is_unique_violation())
}

/// Lock the wallets of `user_ids` in ascending id order.
///
/// A movement that touches two wallets (a tip credits one account and debits another) takes the
/// locks in one global order, so two tips in opposite directions cannot deadlock in InnoDB.
pub async fn lock_wallets(tx: &mut Transaction<'_, MySql>, user_ids: &[i64]) -> sqlx::Result<()> {
    let mut ids = user_ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let now = chrono::Utc::now().naive_utc();
    for user_id in ids {
        sqlx::query(
            "INSERT INTO user_wallets (user_id, balance, version, created_at, updated_at) \
             VALUES (?, 0, 0, ?, ?) ON DUPLICATE KEY UPDATE user_id = user_id",
        )
        .bind(user_id)
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        let _: i64 =
            sqlx::query_scalar("SELECT balance FROM user_wallets WHERE user_id = ? FOR UPDATE")
                .bind(user_id)
                .fetch_one(&mut **tx)
                .await?;
    }
    Ok(())
}

/// Lock one ledger row, so two replays of the same movement repair it one at a time.
pub async fn lock_transaction(tx: &mut Transaction<'_, MySql>, id: i64) -> sqlx::Result<()> {
    let _: i64 = sqlx::query_scalar("SELECT id FROM coin_transactions WHERE id = ? FOR UPDATE")
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(())
}

/// The ledger row for one idempotency key, if any.
/// The ledger row for one idempotency key, if any.
pub async fn transaction_by_key(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    key: &str,
) -> sqlx::Result<Option<TransactionRow>> {
    let sql = format!(
        "SELECT {} FROM coin_transactions WHERE idempotency_key = ?",
        TransactionRow::COLUMNS
    );
    sqlx::query_as::<_, TransactionRow>(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(&mut **tx)
        .await
}

/// The same row, read with `FOR UPDATE` so the answer is **current**.
///
/// This matters after a blocking lock. The first read of a transaction fixes its REPEATABLE READ
/// snapshot, so a plain `SELECT` repeated after `SELECT … FOR UPDATE` on the wallet still cannot
/// see a row a parallel request committed in between — measured as `1062 Duplicate entry
/// 'unlock:…'` on four parallel unlocks. A locking read always reads the latest committed version.
///
/// It is only safe *after* the wallet lock: on a key nobody has used yet it takes a gap lock, and
/// two transactions holding that gap while each waits for the other's insert-intention lock is a
/// textbook InnoDB deadlock. Called in that order, the wallet lock already serialises the account.
pub async fn transaction_by_key_locked(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    key: &str,
) -> sqlx::Result<Option<TransactionRow>> {
    let sql = format!(
        "SELECT {} FROM coin_transactions WHERE idempotency_key = ? FOR UPDATE",
        TransactionRow::COLUMNS
    );
    sqlx::query_as::<_, TransactionRow>(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(&mut **tx)
        .await
}

async fn transaction_by_id(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    id: i64,
) -> sqlx::Result<Option<TransactionRow>> {
    let sql = format!(
        "SELECT {} FROM coin_transactions WHERE id = ?",
        TransactionRow::COLUMNS
    );
    sqlx::query_as::<_, TransactionRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

/// One ledger row by id (outside a transaction).
pub async fn transaction(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<TransactionRow>> {
    let sql = format!(
        "SELECT {} FROM coin_transactions WHERE id = ?",
        TransactionRow::COLUMNS
    );
    sqlx::query_as::<_, TransactionRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The balance of one account (`0` when no wallet row exists yet).
pub async fn balance(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    let value: Option<i64> =
        sqlx::query_scalar("SELECT balance FROM user_wallets WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    Ok(value.unwrap_or(0))
}

/// A wallet row, created on first read so the API can answer `balance: 0`.
pub async fn wallet(pool: &MySqlPool, user_id: i64) -> sqlx::Result<WalletRow> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT IGNORE INTO user_wallets (user_id, balance, version, created_at, updated_at) \
         VALUES (?, 0, 0, ?, ?)",
    )
    .bind(user_id)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    sqlx::query_as::<_, WalletRow>(
        "SELECT id, user_id, balance, version FROM user_wallets WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// One page of an account's ledger, newest first.
pub async fn transactions(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<TransactionRow>> {
    let sql = format!(
        "SELECT {} FROM coin_transactions WHERE user_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
        TransactionRow::COLUMNS
    );
    sqlx::query_as::<_, TransactionRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// How many ledger rows the account has (the wallet's `total`).
pub async fn transaction_count(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM coin_transactions WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

// ── Chapter unlocks ────────────────────────────────────────────────────────

/// The unlock row of one `(user, chapter)`, if it was bought.
pub async fn unlock(
    pool: &MySqlPool,
    user_id: i64,
    chapter_id: i64,
) -> sqlx::Result<Option<UnlockRow>> {
    sqlx::query_as::<_, UnlockRow>(
        "SELECT id, user_id, chapter_id, price_at_time, coin_transaction_id \
         FROM chapter_unlocks WHERE user_id = ? AND chapter_id = ?",
    )
    .bind(user_id)
    .bind(chapter_id)
    .fetch_optional(pool)
    .await
}

/// Which of `chapter_ids` this account has already bought.
///
/// The chapter list needs the answer for a whole page at once: one query per row would turn a
/// table of contents into N+1 round trips, and the reader route requests it on every view.
pub async fn unlocked_chapter_ids(
    pool: &MySqlPool,
    user_id: i64,
    chapter_ids: &[i64],
) -> sqlx::Result<std::collections::HashSet<i64>> {
    if chapter_ids.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("SELECT chapter_id FROM chapter_unlocks WHERE user_id = ");
    builder.push_bind(user_id);
    builder.push(" AND chapter_id IN (");
    let mut separated = builder.separated(", ");
    for id in chapter_ids {
        separated.push_bind(*id);
    }
    separated.push_unseparated(")");
    let rows: Vec<i64> = builder.build_query_scalar().fetch_all(pool).await?;
    Ok(rows.into_iter().collect())
}

/// The unlock row of one `(user, chapter)`, read inside a transaction — **with a lock**.
///
/// Every read that decides whether a money transaction writes must be a locking read: the first
/// plain `SELECT` of a transaction fixes its REPEATABLE READ snapshot, so a row a parallel request
/// committed before this transaction got the wallet lock would stay invisible (measured: three of
/// four parallel unlocks failed on `uq_chapter_unlocks_user_chapter`).
pub async fn unlock_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    chapter_id: i64,
) -> sqlx::Result<Option<UnlockRow>> {
    sqlx::query_as::<_, UnlockRow>(
        "SELECT id, user_id, chapter_id, price_at_time, coin_transaction_id \
         FROM chapter_unlocks WHERE user_id = ? AND chapter_id = ? FOR UPDATE",
    )
    .bind(user_id)
    .bind(chapter_id)
    .fetch_optional(&mut **tx)
    .await
}

/// Record a purchase inside the transaction that charged for it.
pub async fn create_unlock_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    chapter_id: i64,
    price_at_time: i64,
    coin_transaction_id: i64,
) -> sqlx::Result<UnlockRow> {
    let now = chrono::Utc::now().naive_utc();
    let inserted = sqlx::query(
        "INSERT INTO chapter_unlocks (user_id, chapter_id, price_at_time, coin_transaction_id, \
         created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(chapter_id)
    .bind(price_at_time)
    .bind(coin_transaction_id)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await;

    match inserted {
        Ok(_) => {}
        // `uq_chapter_unlocks_user_chapter` is the last line of defence against a double sale. The
        // wallet row lock makes this unreachable for a real request; refusing keeps this
        // transaction's charge from committing next to another request's row.
        Err(error) if is_duplicate_key(&error) => return Err(sqlx::Error::RowNotFound),
        Err(error) => return Err(error),
    }
    unlock_in_tx(tx, user_id, chapter_id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

// ── Tips ───────────────────────────────────────────────────────────────────

/// Insert a tip inside the transaction that moved the coins.
#[allow(clippy::too_many_arguments)]
pub async fn create_tip_in_tx(
    tx: &mut Transaction<'_, MySql>,
    from_user_id: i64,
    to_user_id: i64,
    amount: i64,
    platform_fee: i64,
    net_amount: i64,
    coin_transaction_id: i64,
    message: Option<&str>,
) -> sqlx::Result<TipRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO tips (from_user_id, to_user_id, amount, platform_fee, net_amount, \
         coin_transaction_id, message, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(from_user_id)
    .bind(to_user_id)
    .bind(amount)
    .bind(platform_fee)
    .bind(net_amount)
    .bind(coin_transaction_id)
    .bind(message)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    tip_by_transaction_in_tx(tx, coin_transaction_id)
        .await?
        .filter(|row| row.id == result.last_insert_id() as i64)
        .ok_or(sqlx::Error::RowNotFound)
}

/// The tip a ledger row belongs to (the idempotent replay path) — read with a lock, so the answer
/// is current inside the transaction (see [`unlock_in_tx`]).
pub async fn tip_by_transaction_in_tx(
    tx: &mut Transaction<'_, MySql>,
    coin_transaction_id: i64,
) -> sqlx::Result<Option<TipRow>> {
    sqlx::query_as::<_, TipRow>(
        "SELECT id, from_user_id, to_user_id, amount, platform_fee, net_amount, \
         coin_transaction_id, message FROM tips WHERE coin_transaction_id = ? FOR UPDATE",
    )
    .bind(coin_transaction_id)
    .fetch_optional(&mut **tx)
    .await
}

// ── Author earnings ────────────────────────────────────────────────────────

/// Insert one earnings row (`pending` or `available`, depending on the source).
#[allow(clippy::too_many_arguments)]
pub async fn create_earning_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    amount: i64,
    source: &str,
    source_id: i64,
    status: &str,
    available_at: Option<chrono::NaiveDateTime>,
) -> sqlx::Result<i64> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO author_earnings (user_id, amount, source, source_id, status, available_at, \
         paid_out_coins, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(user_id)
    .bind(amount)
    .bind(source)
    .bind(source_id)
    .bind(status)
    .bind(available_at)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(result.last_insert_id() as i64)
}

/// The earning one `(source, source_id)` already recorded, if any — read with a lock.
///
/// A repair reads this before inserting: a crash may have stopped between the unlock row and its
/// earning, and an author must not be paid twice for one purchase. The lock is what makes the answer
/// current inside a REPEATABLE READ transaction (see [`unlock_in_tx`]).
pub async fn earning_for_source_in_tx(
    tx: &mut Transaction<'_, MySql>,
    source: &str,
    source_id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM author_earnings WHERE source = ? AND source_id = ? LIMIT 1 FOR UPDATE",
    )
    .bind(source)
    .bind(source_id)
    .fetch_optional(&mut **tx)
    .await
}

/// One page of an author's earnings, newest first.
pub async fn earnings(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<EarningRow>> {
    sqlx::query_as::<_, EarningRow>(
        "SELECT id, user_id, amount, source, source_id, status, available_at, paid_out_coins, \
         paid_out_at, created_at FROM author_earnings WHERE user_id = ? \
         ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(user_id)
    .bind(limit)
    .bind(skip)
    .fetch_all(pool)
    .await
}

/// How many earnings rows the author has.
pub async fn earning_count(pool: &MySqlPool, user_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM author_earnings WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

/// `(pending, available, paid_out)` totals for one author.
///
/// Each aggregate is a separate `SUM` over a filtered set; `paid_out` sums what was actually
/// withdrawn (`paid_out_coins`), not the gross amount of a `paid_out` row.
pub async fn earning_totals(pool: &MySqlPool, user_id: i64) -> sqlx::Result<(i64, i64, i64)> {
    let pending: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(amount), 0) AS SIGNED) FROM author_earnings \
         WHERE user_id = ? AND status = 'pending'",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let available: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(amount - paid_out_coins), 0) AS SIGNED) FROM author_earnings \
         WHERE user_id = ? AND status = 'available'",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let paid_out: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(paid_out_coins), 0) AS SIGNED) FROM author_earnings \
         WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok((pending, available, paid_out))
}

/// Release every mature `pending` earning to `available`; returns `(rows, coins)`.
pub async fn release_due_earnings(pool: &MySqlPool) -> sqlx::Result<(i64, i64)> {
    let now = chrono::Utc::now().naive_utc();
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, amount FROM author_earnings \
         WHERE status = 'pending' AND (available_at IS NULL OR available_at <= ?)",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    for (id, _amount) in &rows {
        sqlx::query("UPDATE author_earnings SET status = 'available', updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok((
        rows.len() as i64,
        rows.iter().map(|(_, amount)| *amount).sum(),
    ))
}

// ── Payout requests ────────────────────────────────────────────────────────

/// Insert a payout request and return it.
pub async fn create_payout(
    pool: &MySqlPool,
    user_id: i64,
    amount: i64,
    payment_method: &str,
    notes: Option<&str>,
) -> sqlx::Result<PayoutRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO payout_requests (user_id, amount, status, payment_method, notes, \
         created_at, updated_at) VALUES (?, ?, 'pending', ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(amount)
    .bind(payment_method)
    .bind(notes)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    payout(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// One payout request by id.
pub async fn payout(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<PayoutRow>> {
    sqlx::query_as::<_, PayoutRow>(PayoutRow::SELECT)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// One page of an author's own payout requests, newest first.
pub async fn payouts_for_user(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<PayoutRow>> {
    let sql = format!(
        "{} WHERE user_id = ? ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
        PayoutRow::SELECT_ALL
    );
    sqlx::query_as::<_, PayoutRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// The admin payout filters, shared by the page query and its `COUNT(*)` (ADR-116).
#[derive(Debug, Default, Clone)]
pub struct PayoutFilters<'a> {
    pub status: Option<&'a str>,
}

/// Append the shared `WHERE` clause for a payout query.
fn push_payout_filters(builder: &mut QueryBuilder<MySql>, filters: &PayoutFilters<'_>) {
    if let Some(status) = filters.status {
        builder.push(" WHERE status = ");
        builder.push_bind(status.to_owned());
    }
}

/// The admin list: every payout request, filtered by status when given.
///
/// `order` is a whitelisted clause built by [`payout_order`]; a filter value is bound.
pub async fn payouts(
    pool: &MySqlPool,
    filters: &PayoutFilters<'_>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> sqlx::Result<Vec<PayoutRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(PayoutRow::SELECT_ALL);
    push_payout_filters(&mut builder, filters);
    builder.push(" ");
    builder.push(order);
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<PayoutRow>().fetch_all(pool).await
}

/// How many requests the same filters match — the admin page's "of N" (ADR-116).
pub async fn payouts_total(pool: &MySqlPool, filters: &PayoutFilters<'_>) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM payout_requests");
    push_payout_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// The orderings `/admin/payout-requests` accepts (the Python `sorting({...})` whitelist).
///
/// Every accepted ordering ends on `id` in the same direction as its column: a second-precision
/// timestamp or an amount is not a total order, and `LIMIT/OFFSET` on tied rows would repeat one
/// and skip another (ADR-134, generalised in ADR-140). `id` alone needs no tiebreaker.
pub fn payout_order(column: &str, descending: bool) -> Option<&'static str> {
    let direction = if descending { "DESC" } else { "ASC" };
    Some(match (column, direction) {
        ("id", "DESC") => "ORDER BY id DESC",
        ("id", "ASC") => "ORDER BY id ASC",
        ("user_id", "DESC") => "ORDER BY user_id DESC, id DESC",
        ("user_id", "ASC") => "ORDER BY user_id ASC, id ASC",
        ("amount", "DESC") => "ORDER BY amount DESC, id DESC",
        ("amount", "ASC") => "ORDER BY amount ASC, id ASC",
        ("status", "DESC") => "ORDER BY status DESC, id DESC",
        ("status", "ASC") => "ORDER BY status ASC, id ASC",
        ("payment_method", "DESC") => "ORDER BY payment_method DESC, id DESC",
        ("payment_method", "ASC") => "ORDER BY payment_method ASC, id ASC",
        ("created_at", "DESC") => "ORDER BY created_at DESC, id DESC",
        ("created_at", "ASC") => "ORDER BY created_at ASC, id ASC",
        ("updated_at", "DESC") => "ORDER BY updated_at DESC, id DESC",
        ("updated_at", "ASC") => "ORDER BY updated_at ASC, id ASC",
        _ => return None,
    })
}

/// One payout request, read with `FOR UPDATE` inside the caller's transaction.
///
/// The decision below reads the row, refuses a decided one, and debits the earnings — three steps
/// that must see the same row. A plain read let two operators both see `pending` (ADR-120).
pub async fn payout_for_update(
    tx: &mut Transaction<'_, MySql>,
    id: i64,
) -> sqlx::Result<Option<PayoutRow>> {
    // Both halves are compile-time constants; nothing here comes from a caller.
    let sql = sqlx::AssertSqlSafe(format!("{} WHERE id = ? FOR UPDATE", PayoutRow::SELECT_ALL));
    sqlx::query_as::<_, PayoutRow>(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

/// Apply a status decision to a payout request, refusing to overwrite a decided one.
///
/// Returns `false` when the row was already decided — the compare-and-set is the second half of the
/// lock above, so a decision that slipped past the read cannot write twice either.
pub async fn update_payout_in_tx(
    tx: &mut Transaction<'_, MySql>,
    id: i64,
    status: &str,
    notes: Option<&str>,
    processed_by: i64,
) -> sqlx::Result<bool> {
    let now = chrono::Utc::now().naive_utc();
    let affected = sqlx::query(
        "UPDATE payout_requests SET status = ?, notes = COALESCE(?, notes), processed_by_id = ?, \
         processed_at = ?, updated_at = ? \
         WHERE id = ? AND status NOT IN ('approved', 'rejected', 'paid', 'failed')",
    )
    .bind(status)
    .bind(notes)
    .bind(if processed_by == 0 {
        None
    } else {
        Some(processed_by)
    })
    .bind(now)
    .bind(now)
    .bind(id)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    Ok(affected == 1)
}

/// Mark part of an author's available earnings as withdrawn (the payout bookkeeping).
///
/// Runs in the caller's transaction and locks the rows it is about to write (`FOR UPDATE`), then
/// writes each with a compare-and-set on the value it read. Both halves are load-bearing: without
/// the lock two decisions read the same `paid_out_coins`; without the CAS a write that lost the lock
/// race would still overwrite the newer value (ADR-120). Two earnings rows are needed to see the
/// loss — a single row caps it, because `take` is `min(amount, total - paid)`.
pub async fn consume_available_earnings_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    mut amount: i64,
) -> sqlx::Result<()> {
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT id, amount, paid_out_coins FROM author_earnings \
         WHERE user_id = ? AND status = 'available' AND amount > paid_out_coins \
         ORDER BY id FOR UPDATE",
    )
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let now = chrono::Utc::now().naive_utc();
    for (id, total, paid) in rows {
        if amount <= 0 {
            break;
        }
        let take = amount.min(total - paid);
        let new_paid = paid + take;
        let status = if new_paid >= total {
            "paid_out"
        } else {
            "available"
        };
        let affected = sqlx::query(
            "UPDATE author_earnings SET paid_out_coins = ?, status = ?, paid_out_at = ?, \
             updated_at = ? WHERE id = ? AND paid_out_coins = ?",
        )
        .bind(new_paid)
        .bind(status)
        .bind(if status == "paid_out" {
            Some(now)
        } else {
            None
        })
        .bind(now)
        .bind(id)
        .bind(paid)
        .execute(&mut **tx)
        .await?
        .rows_affected();
        if affected != 1 {
            // The row moved under us despite the lock: refuse the whole debit rather than leave the
            // ledger half-written. The caller's transaction rolls back.
            return Err(sqlx::Error::Protocol(format!(
                "author_earnings {id} changed while it was locked"
            )));
        }
        amount -= take;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payout list pages by `LIMIT/OFFSET`; every accepted ordering ends on `id` in the same
    /// direction so a page of tied rows (same amount, same second) is still a total order
    /// (ADR-134, ADR-140).
    #[test]
    fn every_payout_ordering_breaks_ties_by_id() {
        let columns = [
            "id",
            "user_id",
            "amount",
            "status",
            "payment_method",
            "created_at",
            "updated_at",
        ];
        for column in columns {
            let descending = payout_order(column, true).expect(column);
            let ascending = payout_order(column, false).expect(column);
            if column == "id" {
                assert_eq!(descending, "ORDER BY id DESC");
                assert_eq!(ascending, "ORDER BY id ASC");
                continue;
            }
            assert!(
                descending.ends_with(", id DESC"),
                "{column} DESC cannot order tied rows: {descending}"
            );
            assert!(
                ascending.ends_with(", id ASC"),
                "{column} ASC cannot order tied rows: {ascending}"
            );
        }
        assert!(payout_order("drop table", true).is_none());
    }
}
