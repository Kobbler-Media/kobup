use serde::Serialize;
use uuid::Uuid;

use super::hash_token;
use super::projects::Project;
use crate::DbPool;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub id: String,
    pub name: String,
    /// The names of the apps it gives access to.
    pub apps: String,
    pub expires_at: String,
    pub used_at: Option<String>,
    /// Null once that account is deleted.
    pub used_by: Option<String>,
    pub created_at: String,
}

pub async fn list(pool: &DbPool) -> super::Result<Vec<Invite>> {
    sqlx::query_as!(
        Invite,
        r#"SELECT i.id, i.name, i.expires_at, i.used_at, i.created_at, u.email AS "used_by?: String",
         COALESCE((SELECT group_concat(p.name, ', ') FROM invite_projects ip JOIN projects p ON p.id = ip.project_id
          WHERE ip.invite_id = i.id), '') AS "apps!: String"
         FROM invites i LEFT JOIN users u ON u.id = i.user_id
         ORDER BY i.created_at DESC, i.id DESC"#,
    )
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &DbPool,
    name: &str,
    token: &str,
    expires_at: &str,
    project_ids: &[String],
) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    let token_hash = hash_token(token);
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "INSERT INTO invites (id, name, token_hash, expires_at) VALUES (?, ?, ?, ?)",
        id,
        name,
        token_hash,
        expires_at,
    )
    .execute(&mut *tx)
    .await?;
    for project_id in project_ids {
        sqlx::query!(
            "INSERT INTO invite_projects (invite_id, project_id) VALUES (?, ?) ON CONFLICT DO NOTHING",
            id,
            project_id,
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// The id of an invite that can still be used.
pub async fn find_open(pool: &DbPool, token: &str) -> super::Result<Option<String>> {
    let token_hash = hash_token(token);
    sqlx::query_scalar!(
        "SELECT id FROM invites WHERE token_hash = ? AND used_at IS NULL AND expires_at > datetime('now')",
        token_hash,
    )
    .fetch_optional(pool)
    .await
}

pub async fn projects(pool: &DbPool, id: &str) -> super::Result<Vec<Project>> {
    sqlx::query_as!(
        Project,
        r#"SELECT p.id, p.slug, p.name, p.description, p.package_name, p.visibility, p.default_channel, p.source_type, p.source_config_json, p.allowed_signing_fingerprints_json, p.icon_path, p.icon_version, p.icon_custom as "icon_custom: bool", p.max_releases_per_channel, p.created_at, p.updated_at
         FROM projects p JOIN invite_projects i ON i.project_id = p.id WHERE i.invite_id = ? ORDER BY p.name"#,
        id,
    )
    .fetch_all(pool)
    .await
}

/// Uses the invite up for a new account with its apps. Returns the user's id, or None if someone
/// else got there first. An email that is taken fails as a unique violation and leaves it open.
pub async fn accept(
    pool: &DbPool,
    invite_id: &str,
    email: &str,
    password_hash: &str,
) -> super::Result<Option<String>> {
    let user_id = Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    // First, so that a second acceptance waits for this one and then finds it used.
    let used = sqlx::query!(
        "UPDATE invites SET used_at = datetime('now') WHERE id = ? AND used_at IS NULL AND expires_at > datetime('now')",
        invite_id,
    )
    .execute(&mut *tx)
    .await?;
    if used.rows_affected() == 0 {
        return Ok(None);
    }
    sqlx::query!(
        "INSERT INTO users (id, email, password_hash, role, limited) VALUES (?, ?, ?, 'viewer', 1)",
        user_id,
        email,
        password_hash,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE invites SET user_id = ? WHERE id = ?",
        user_id,
        invite_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO user_projects (user_id, project_id) SELECT ?, project_id FROM invite_projects WHERE invite_id = ?",
        user_id,
        invite_id,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(user_id))
}

pub async fn delete(pool: &DbPool, id: &str) -> super::Result<bool> {
    let result = sqlx::query!("DELETE FROM invites WHERE id = ?", id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}
