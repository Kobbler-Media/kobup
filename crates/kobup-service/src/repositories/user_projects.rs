use crate::DbPool;

pub async fn list(pool: &DbPool, user_id: &str) -> super::Result<Vec<String>> {
    sqlx::query_scalar!(
        "SELECT project_id FROM user_projects WHERE user_id = ? ORDER BY project_id",
        user_id,
    )
    .fetch_all(pool)
    .await
}

/// Limits the user to these projects, or lifts the limit with None.
pub async fn set(
    pool: &DbPool,
    user_id: &str,
    project_ids: Option<&[String]>,
) -> super::Result<()> {
    let limited = project_ids.is_some();
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "UPDATE users SET limited = ? WHERE id = ?",
        limited,
        user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM user_projects WHERE user_id = ?", user_id)
        .execute(&mut *tx)
        .await?;
    for project_id in project_ids.unwrap_or_default() {
        sqlx::query!(
            "INSERT INTO user_projects (user_id, project_id) VALUES (?, ?) ON CONFLICT DO NOTHING",
            user_id,
            project_id,
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
