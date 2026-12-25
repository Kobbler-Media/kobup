use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{GithubError, Source};
use crate::config::Config;
use crate::{apk, http};

const PAGE_SIZE: usize = 100;

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    pub published_at: Option<DateTime<Utc>>,
    pub assets: Vec<Asset>,
}

#[derive(Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub browser_download_url: String,
    pub digest: Option<String>,
}

#[derive(Deserialize)]
struct Comparison {
    commits: Vec<ComparedCommit>,
}

#[derive(Deserialize)]
struct ComparedCommit {
    commit: CommitDetail,
}

#[derive(Deserialize)]
struct CommitDetail {
    message: String,
}

pub struct Api<'a> {
    pub config: &'a Config,
    pub source: &'a Source,
}

impl Api<'_> {
    fn request(&self, url: &str) -> reqwest::RequestBuilder {
        let req = http::client().get(url);
        match &self.config.github_token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, GithubError> {
        let Source { owner, repo, .. } = self.source;
        let url = format!("{}/repos/{owner}/{repo}/{path}", self.config.github_api_url);
        let resp = self
            .request(&url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?;
        match resp.status() {
            s if s.is_success() => Ok(resp.json().await?),
            reqwest::StatusCode::NOT_FOUND => Err(GithubError::NotFound),
            status => Err(GithubError::Refused {
                status,
                body: resp.text().await.unwrap_or_default(),
            }),
        }
    }

    pub async fn releases(&self) -> Result<Vec<Release>, GithubError> {
        let mut all = Vec::new();
        for page in 1.. {
            let found: Vec<Release> = self
                .get(&format!("releases?per_page={PAGE_SIZE}&page={page}"))
                .await?;
            let last = found.len() < PAGE_SIZE;
            all.extend(found);
            if last {
                break;
            }
        }
        Ok(all)
    }

    /// The release GitHub marks as latest, which its owner can choose.
    pub async fn latest_tag(&self) -> Result<Option<String>, GithubError> {
        match self.get::<Release>("releases/latest").await {
            Ok(release) => Ok(Some(release.tag_name)),
            Err(GithubError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The first line of each commit in `range` (`old...new`), newest first.
    pub async fn commit_subjects(&self, range: &str) -> Result<Vec<String>, GithubError> {
        let comparison: Comparison = self.get(&format!("compare/{range}")).await?;
        Ok(comparison
            .commits
            .iter()
            .rev()
            .filter_map(|c| c.commit.message.lines().next())
            .map(str::to_string)
            .collect())
    }

    pub async fn download(&self, asset: &Asset) -> Result<Vec<u8>, GithubError> {
        // Private repositories only serve assets through the API, whose rate limit is too low to
        // use without a token.
        let req = if self.config.github_token.is_some() {
            self.request(&asset.url)
                .header("Accept", "application/octet-stream")
        } else {
            self.request(&asset.browser_download_url)
        };
        let bytes = req.send().await?.error_for_status()?.bytes().await?;
        if let Some(expected) = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            && apk::compute_sha256(&bytes) != expected
        {
            return Err(GithubError::Corrupt(asset.name.clone()));
        }
        Ok(bytes.to_vec())
    }
}
