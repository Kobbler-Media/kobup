mod api;
mod notes;

use std::sync::Arc;

use dashmap::{DashMap, DashSet, Entry};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tracing::{error, info, warn};

use crate::config::Config;
use crate::release_ingest::{self, ApkFile, IngestError, NewRelease};
use crate::repositories::github_releases::{self, GithubRelease, IndexedRelease};
use crate::repositories::projects::{self, Project};
use crate::repositories::{channels, releases};
use crate::storage::LocalStorage;
use crate::{DbPool, apk, versions};
use api::{Api, Asset};

const DEFAULT_ASSET_PATTERN: &str = r"\.apk$";

/// Alpine Linux packages are also named .apk, but are gzipped tarballs where Android's are ZIPs.
fn is_alpine_package(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub owner: String,
    pub repo: String,
    pub release_asset_pattern: Option<String>,
}

impl Source {
    pub fn of(project: &Project) -> Option<Self> {
        if project.source_type != "github" {
            return None;
        }
        serde_json::from_str(project.source_config_json.as_deref()?).ok()
    }

    /// Both names end up in API paths requested with the server's token.
    fn validate(&self) -> Result<(), GithubError> {
        let valid = |name: &str| {
            !name.is_empty()
                && !name.starts_with('.')
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        };
        if !valid(&self.owner) || !valid(&self.repo) {
            return Err(GithubError::Invalid(
                "repository must be given as owner/name".into(),
            ));
        }
        self.asset_pattern().map(drop)
    }

    fn asset_pattern(&self) -> Result<Regex, GithubError> {
        let pattern = self
            .release_asset_pattern
            .as_deref()
            .unwrap_or(DEFAULT_ASSET_PATTERN);
        Regex::new(pattern).map_err(|e| GithubError::Invalid(format!("invalid asset pattern: {e}")))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GithubError {
    #[error("{0}")]
    Invalid(String),
    #[error("GitHub has no such repository, or it is private and this server has no token for it")]
    NotFound,
    #[error("GitHub answered {status}: {body}")]
    Refused {
        status: reqwest::StatusCode,
        body: String,
    },
    #[error("{0} does not match the checksum GitHub has for it")]
    Corrupt(String),
    #[error("could not reach GitHub: {0}")]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Ingest(#[from] IngestError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

enum Fetch {
    Running,
    Failed(String),
}

pub struct Github {
    pool: DbPool,
    storage: Arc<LocalStorage>,
    config: Arc<Config>,
    /// A release's APKs are held in memory while they are stored, so one release at a time.
    ingesting: Mutex<()>,
    /// By index entry.
    fetches: DashMap<String, Fetch>,
    /// Projects being checked.
    checking: DashSet<String>,
    /// Why the last check of a project failed.
    errors: DashMap<String, String>,
}

impl Github {
    pub fn new(pool: DbPool, storage: Arc<LocalStorage>, config: Arc<Config>) -> Arc<Self> {
        Arc::new(Self {
            pool,
            storage,
            config,
            ingesting: Mutex::new(()),
            fetches: DashMap::new(),
            checking: DashSet::new(),
            errors: DashMap::new(),
        })
    }

    pub fn last_error(&self, project_id: &str) -> Option<String> {
        self.errors.get(project_id).map(|e| e.clone())
    }

    /// Indexes the repository before saving it, so a wrong one is refused rather than saved.
    pub async fn link(&self, project: &Project, source: Source) -> Result<(), GithubError> {
        source.validate()?;
        self.index(project, &source).await?;
        projects::update(
            &self.pool,
            &project.id,
            &projects::UpdateProjectInput {
                source_type: Some("github".into()),
                source_config_json: Some(Some(serde_json::to_string(&source)?)),
                ..Default::default()
            },
        )
        .await?;
        Ok(())
    }

    /// Releases already fetched stay: devices may be running them.
    pub async fn unlink(&self, project_id: &str) -> Result<(), GithubError> {
        projects::update(
            &self.pool,
            project_id,
            &projects::UpdateProjectInput {
                source_type: Some("manual".into()),
                source_config_json: Some(None),
                ..Default::default()
            },
        )
        .await?;
        github_releases::replace(&self.pool, project_id, &[]).await?;
        self.errors.remove(project_id);
        Ok(())
    }

    pub fn is_checking(&self, project_id: &str) -> bool {
        self.checking.contains(project_id)
    }

    /// Refreshes the project's history and stores its latest release, in the background unless
    /// that is already under way.
    pub fn start_check(self: &Arc<Self>, project: Project) {
        if self.checking.insert(project.id.clone()) {
            let this = self.clone();
            tokio::spawn(async move { this.check(&project).await });
        }
    }

    async fn check(&self, project: &Project) {
        let result = async {
            let source = Source::of(project)
                .ok_or_else(|| GithubError::Invalid("no repository is linked".into()))?;
            self.index(project, &source).await?;
            self.store_latest(project, &source).await
        }
        .await;
        match result {
            Ok(()) => {
                self.errors.remove(&project.id);
            }
            Err(e) => {
                warn!(project_slug = %project.slug, error = %e, "GitHub check failed");
                self.errors.insert(project.id.clone(), e.to_string());
            }
        }
        self.checking.remove(&project.id);
    }

    async fn index(&self, project: &Project, source: &Source) -> Result<(), GithubError> {
        let api = Api {
            config: &self.config,
            source,
        };
        let pattern = source.asset_pattern()?;
        let known = github_releases::list(&self.pool, &project.id).await?;
        let mut indexed = Vec::new();
        for release in api.releases().await? {
            let assets: Vec<Asset> = release
                .assets
                .into_iter()
                .filter(|a| pattern.is_match(&a.name))
                .collect();
            let Some(published_at) = release.published_at.filter(|_| !release.draft) else {
                continue;
            };
            if assets.is_empty() {
                continue;
            }
            let before = known.iter().find(|k| k.tag == release.tag_name);
            indexed.push(IndexedRelease {
                notes: notes::resolve(&api, release.body, before).await,
                tag: release.tag_name,
                prerelease: release.prerelease,
                published_at: published_at.format("%Y-%m-%d %H:%M:%S").to_string(),
                assets_json: serde_json::to_string(&assets)?,
            });
        }
        github_releases::replace(&self.pool, &project.id, &indexed).await?;
        self.match_uploads(project).await?;
        Ok(())
    }

    /// Ties releases that reached this server another way to their tags, and gives them its notes.
    async fn match_uploads(&self, project: &Project) -> Result<(), GithubError> {
        let stored = releases::list_by_project(&self.pool, &project.id).await?;
        for entry in github_releases::list(&self.pool, &project.id).await? {
            for release in stored.iter().filter(|r| versions::is_same(&entry, r)) {
                github_releases::set_version_code(&self.pool, &entry.id, release.version_code)
                    .await?;
                if let Some(notes) = &entry.notes {
                    releases::fill_notes(&self.pool, &release.id, notes).await?;
                }
            }
        }
        Ok(())
    }

    async fn store_latest(&self, project: &Project, source: &Source) -> Result<(), GithubError> {
        let api = Api {
            config: &self.config,
            source,
        };
        let entries = github_releases::list(&self.pool, &project.id).await?;
        let marked = api.latest_tag().await?;
        // The marked one may have no APK, in a repository that releases other things as well.
        let latest = entries
            .iter()
            .find(|e| marked.as_ref() == Some(&e.tag))
            .or_else(|| entries.iter().find(|e| !e.prerelease));
        match latest {
            Some(entry) => self.store(project, source, entry).await,
            None => Ok(()),
        }
    }

    async fn store(
        &self,
        project: &Project,
        source: &Source,
        entry: &GithubRelease,
    ) -> Result<(), GithubError> {
        let _ingesting = self.ingesting.lock().await;
        let Some(channel) =
            channels::get_by_name(&self.pool, &project.id, &project.default_channel).await?
        else {
            return Err(GithubError::Invalid(format!(
                "channel '{}' not found for this project",
                project.default_channel
            )));
        };
        if versions::stored(&self.pool, &channel.id, entry)
            .await?
            .is_some()
        {
            return Ok(());
        }

        let api = Api {
            config: &self.config,
            source,
        };
        let assets: Vec<Asset> = serde_json::from_str(&entry.assets_json)?;
        let mut apks = Vec::with_capacity(assets.len());
        for asset in assets {
            info!(project_slug = %project.slug, asset = %asset.name, "downloading GitHub release asset");
            let bytes = api.download(&asset).await?;
            if is_alpine_package(&bytes) {
                info!(project_slug = %project.slug, asset = %asset.name, "skipping Alpine Linux package");
                continue;
            }
            apks.push(ApkFile {
                bytes,
                file_name: asset.name,
            });
        }
        if apks.is_empty() {
            return Err(GithubError::Invalid(format!(
                "{} has no Android APK, only Alpine Linux packages",
                entry.tag
            )));
        }

        // The tag need not resemble the version inside, so the same build may be here after all.
        let version_code = apks
            .iter()
            .find_map(|a| apk::extract_metadata(&a.bytes).ok()?.version_code)
            .map(i64::from);
        if let Some(code) = version_code
            && releases::get_published_version(&self.pool, &channel.id, code)
                .await?
                .is_some()
        {
            github_releases::set_version_code(&self.pool, &entry.id, code).await?;
            return Ok(());
        }

        let (release, _) = release_ingest::ingest(
            &self.pool,
            &self.storage,
            project,
            NewRelease {
                apks,
                channel_name: channel.name,
                release_notes: entry.notes.clone(),
                publish: true,
                version_code: None,
                // Devices compare this with what is installed, so it has to be the APK's own.
                version_name: None,
                package_name: None,
                profiles: Vec::new(),
                source_type: "github".into(),
                source_ref: Some(entry.tag.clone()),
            },
        )
        .await?;
        github_releases::set_version_code(&self.pool, &entry.id, release.version_code).await?;
        info!(project_slug = %project.slug, tag = %entry.tag, release_id = %release.id, "stored GitHub release");
        Ok(())
    }

    /// Starts fetching a version unless that is under way. An error is why the last try failed,
    /// and is reported once: asking again tries again.
    pub fn fetch(self: &Arc<Self>, project: Project, entry: GithubRelease) -> Result<(), String> {
        let Some(source) = Source::of(&project) else {
            return Err("no repository is linked".into());
        };
        match self.fetches.entry(entry.id.clone()) {
            Entry::Occupied(running) => {
                if matches!(running.get(), Fetch::Running) {
                    return Ok(());
                }
                match running.remove() {
                    Fetch::Failed(message) => Err(message),
                    Fetch::Running => Ok(()),
                }
            }
            Entry::Vacant(slot) => {
                slot.insert(Fetch::Running);
                let this = self.clone();
                tokio::spawn(async move {
                    match this.store(&project, &source, &entry).await {
                        Ok(()) => {
                            this.fetches.remove(&entry.id);
                        }
                        Err(e) => {
                            warn!(project_slug = %project.slug, tag = %entry.tag, error = %e, "GitHub fetch failed");
                            this.fetches.insert(entry.id, Fetch::Failed(e.to_string()));
                        }
                    }
                });
                Ok(())
            }
        }
    }

    pub fn start_polling(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(
                self.config.github_poll_interval_secs,
            ));
            loop {
                interval.tick().await;
                match projects::list(&self.pool).await {
                    Ok(projects) => {
                        for project in projects.iter().filter(|p| p.source_type == "github") {
                            if self.checking.insert(project.id.clone()) {
                                self.check(project).await;
                            }
                        }
                    }
                    Err(e) => error!(error = %e, "failed to list projects for GitHub polling"),
                }
            }
        });
    }
}
