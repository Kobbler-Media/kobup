use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::hash_token;
use crate::DbPool;

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Device {
    pub id: String,
    pub device_name: String,
    pub platform: String,
    pub sdk_int: Option<i64>,
    pub abis_json: String,
    pub is_tv: bool,
    pub kobup_version: Option<String>,
    pub app_version_code: Option<i64>,
    pub last_seen_at: String,
    pub created_at: String,
}

pub struct ListedDevice {
    pub id: String,
    pub device_name: String,
    pub platform: String,
    pub sdk_int: Option<i64>,
    pub abis_json: String,
    pub is_tv: bool,
    pub kobup_version: Option<String>,
    pub app_version_code: Option<i64>,
    pub last_seen_at: String,
    pub created_at: String,
    pub user_email: Option<String>,
    pub guest: bool,
    pub shared_as: Option<String>,
}

pub async fn list(pool: &DbPool) -> super::Result<Vec<ListedDevice>> {
    let rows = sqlx::query_as!(
        ListedDevice,
        r#"SELECT d.id, d.device_name, d.platform, d.sdk_int, d.abis_json, d.is_tv as "is_tv: bool",
         d.kobup_version, d.app_version_code, d.last_seen_at, d.created_at,
         u.email as "user_email?: String", d.guest_id IS NOT NULL as "guest!: bool",
         (SELECT group_concat(s.name, ', ') FROM guest_links g JOIN share_links s ON s.id = g.share_link_id
          WHERE g.guest_id = d.guest_id) as "shared_as?: String"
         FROM devices d LEFT JOIN auth_tokens t ON t.id = d.auth_token_id
         LEFT JOIN users u ON u.id = t.user_id
         ORDER BY d.last_seen_at DESC"#,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_by_id(pool: &DbPool, id: &str) -> super::Result<Option<Device>> {
    let row = sqlx::query_as!(
        Device,
        r#"SELECT id, device_name, platform, sdk_int, abis_json, is_tv as "is_tv: bool", kobup_version, app_version_code, last_seen_at, created_at FROM devices WHERE id = ?"#,
        id,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub struct CreateDeviceInput {
    pub device_name: String,
    pub sdk_int: Option<i64>,
    pub abis_json: String,
    pub is_tv: bool,
    pub kobup_version: Option<String>,
}

pub async fn create(pool: &DbPool, input: &CreateDeviceInput) -> super::Result<Device> {
    let id = Uuid::now_v7().to_string();
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    sqlx::query!(
        "INSERT INTO devices (id, device_name, platform, sdk_int, abis_json, is_tv, kobup_version, last_seen_at, created_at) VALUES (?, ?, 'android', ?, ?, ?, ?, ?, ?)",
        id,
        input.device_name,
        input.sdk_int,
        input.abis_json,
        input.is_tv,
        input.kobup_version,
        now,
        now,
    )
    .execute(pool)
    .await?;

    Ok(Device {
        id,
        device_name: input.device_name.clone(),
        platform: "android".to_string(),
        sdk_int: input.sdk_int,
        abis_json: input.abis_json.clone(),
        is_tv: input.is_tv,
        kobup_version: input.kobup_version.clone(),
        app_version_code: None,
        last_seen_at: now.clone(),
        created_at: now,
    })
}

pub async fn update_heartbeat(
    pool: &DbPool,
    id: &str,
    kobup_version: Option<&str>,
    app_version_code: Option<i64>,
) -> super::Result<bool> {
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let result = sqlx::query!(
        "UPDATE devices SET last_seen_at = ?, kobup_version = COALESCE(?, kobup_version), app_version_code = COALESCE(?, app_version_code) WHERE id = ?",
        now,
        kobup_version,
        app_version_code,
        id,
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Records what the device signed in with. The first sign-in sticks: device ids are not secret, so
/// a later caller must not be able to put its own in place.
pub async fn record_sign_in(pool: &DbPool, id: &str, token: &str) -> super::Result<()> {
    let token_hash = hash_token(token);
    sqlx::query!(
        "UPDATE devices SET \
         auth_token_id = (SELECT id FROM auth_tokens WHERE token_hash = ?1 AND scope = 'device' AND revoked = 0), \
         guest_id = (SELECT id FROM guests WHERE token_hash = ?1) \
         WHERE id = ?2 AND auth_token_id IS NULL AND guest_id IS NULL",
        token_hash,
        id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Deletes the device and signs it out. False when there is no such device.
pub async fn remove(pool: &DbPool, id: &str) -> super::Result<bool> {
    let mut tx = pool.begin().await?;
    let Some(device) = sqlx::query!(
        "DELETE FROM devices WHERE id = ? RETURNING auth_token_id, guest_id",
        id,
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(false);
    };
    sqlx::query!(
        "UPDATE auth_tokens SET revoked = 1 WHERE id = ?",
        device.auth_token_id,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM guests WHERE id = ?", device.guest_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}
