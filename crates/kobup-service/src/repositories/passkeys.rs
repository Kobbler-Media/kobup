use serde::Serialize;
use uuid::Uuid;

use crate::DbPool;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyInfo {
    pub id: String,
    pub name: String,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

pub async fn list(pool: &DbPool, user_id: &str) -> super::Result<Vec<PasskeyInfo>> {
    sqlx::query_as!(
        PasskeyInfo,
        "SELECT id, name, last_used_at, created_at FROM passkeys WHERE user_id = ? ORDER BY created_at DESC, id DESC",
        user_id,
    )
    .fetch_all(pool)
    .await
}

pub async fn credentials(pool: &DbPool, user_id: &str) -> super::Result<Vec<String>> {
    sqlx::query_scalar!(
        "SELECT credential_json FROM passkeys WHERE user_id = ?",
        user_id
    )
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &DbPool,
    user_id: &str,
    name: &str,
    credential_id: &str,
    credential_json: &str,
) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    sqlx::query!(
        "INSERT INTO passkeys (id, user_id, name, credential_id, credential_json) VALUES (?, ?, ?, ?, ?)",
        id,
        user_id,
        name,
        credential_id,
        credential_json,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn record_use(
    pool: &DbPool,
    credential_id: &str,
    credential_json: &str,
) -> super::Result<()> {
    sqlx::query!(
        "UPDATE passkeys SET credential_json = ?, last_used_at = datetime('now') WHERE credential_id = ?",
        credential_json,
        credential_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete(pool: &DbPool, user_id: &str, id: &str) -> super::Result<bool> {
    let result = sqlx::query!(
        "DELETE FROM passkeys WHERE id = ? AND user_id = ?",
        id,
        user_id
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
