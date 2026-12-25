use serde::Serialize;

use crate::DbPool;
use crate::repositories::channels::Channel;
use crate::repositories::github_releases::{self, GithubRelease};
use crate::repositories::projects::Project;
use crate::repositories::releases::{self, Release};

/// A version a device can install: one stored here, or one its GitHub repository still has.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    pub version_name: String,
    /// Unknown until the APK has been here.
    pub version_code: Option<i64>,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
    pub prerelease: bool,
    pub stored: bool,
}

pub enum Found {
    Stored(Release),
    OnGithub(GithubRelease),
}

/// `android-v1.2.3+abc` and `1.2.3` are the same version.
fn bare_version(name: &str) -> &str {
    let start = name.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    name[start..].split('+').next().unwrap_or_default()
}

pub fn is_same(entry: &GithubRelease, release: &Release) -> bool {
    if release.source_type == "github"
        && let Some(tag) = &release.source_ref
    {
        return *tag == entry.tag;
    }
    entry.version_code == Some(release.version_code)
        || bare_version(&entry.tag) == bare_version(&release.version_name)
}

pub async fn stored(
    pool: &DbPool,
    channel_id: &str,
    entry: &GithubRelease,
) -> Result<Option<Release>, sqlx::Error> {
    let published = releases::list_published(pool, channel_id).await?;
    Ok(published.into_iter().find(|r| is_same(entry, r)))
}

/// A repository's releases go to the project's default channel, so only that one has its history.
async fn history(
    pool: &DbPool,
    project: &Project,
    channel: &Channel,
) -> Result<Vec<GithubRelease>, sqlx::Error> {
    if channel.name != project.default_channel {
        return Ok(Vec::new());
    }
    github_releases::list(pool, &project.id).await
}

/// Newest first.
pub async fn list(
    pool: &DbPool,
    project: &Project,
    channel: &Channel,
) -> Result<Vec<Version>, sqlx::Error> {
    let mut history = history(pool, project, channel).await?;
    let mut versions: Vec<Version> = releases::list_published(pool, &channel.id)
        .await?
        .into_iter()
        .map(|release| {
            let entry = history
                .iter()
                .position(|e| is_same(e, &release))
                .map(|i| history.remove(i));
            Version {
                id: release.id,
                version_name: release.version_name,
                version_code: Some(release.version_code),
                prerelease: entry.as_ref().is_some_and(|e| e.prerelease),
                published_at: entry.map(|e| e.published_at).or(release.published_at),
                release_notes: release.release_notes,
                stored: true,
            }
        })
        .collect();
    versions.extend(history.into_iter().map(|entry| Version {
        version_name: bare_version(&entry.tag).to_string(),
        id: entry.id,
        version_code: entry.version_code,
        published_at: Some(entry.published_at),
        release_notes: entry.notes,
        prerelease: entry.prerelease,
        stored: false,
    }));
    // Uploads within one second tie, and are listed by version code already.
    versions.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    Ok(versions)
}

/// `id` is one `list` gave out, perhaps before the version was fetched.
pub async fn find(
    pool: &DbPool,
    project: &Project,
    channel: &Channel,
    id: &str,
) -> Result<Option<Found>, sqlx::Error> {
    let history = history(pool, project, channel).await?;
    if let Some(entry) = history.into_iter().find(|e| e.id == id) {
        return Ok(Some(match stored(pool, &channel.id, &entry).await? {
            Some(release) => Found::Stored(release),
            None => Found::OnGithub(entry),
        }));
    }
    let published = releases::list_published(pool, &channel.id).await?;
    Ok(published
        .into_iter()
        .find(|r| r.id == id)
        .map(Found::Stored))
}

#[cfg(test)]
mod tests {
    use super::bare_version;

    #[test]
    fn tags_and_version_names_compare_by_their_number() {
        for (name, expected) in [
            ("1.2.3", "1.2.3"),
            ("v1.2.3", "1.2.3"),
            ("android-v0.1.22", "0.1.22"),
            ("0.1.22+f7fb5ea", "0.1.22"),
            ("v2.0-beta1", "2.0-beta1"),
            ("nightly", "nightly"),
        ] {
            assert_eq!(bare_version(name), expected);
        }
    }
}
