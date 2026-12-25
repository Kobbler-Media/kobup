use std::sync::LazyLock;

use regex::Regex;

use super::api::Api;
use crate::repositories::github_releases::GithubRelease;

/// All GitHub generates for a release made of direct commits rather than pull requests.
static ONLY_A_COMPARISON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\*\*Full Changelog\*\*: https?://\S+/compare/(\S+)$").expect("valid regex")
});

/// The release's own notes, or the commits it links to when they say nothing else.
pub async fn resolve(
    api: &Api<'_>,
    body: Option<String>,
    before: Option<&GithubRelease>,
) -> Option<String> {
    let body = body
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())?;
    let Some(range) = ONLY_A_COMPARISON.captures(&body).map(|c| c[1].to_string()) else {
        return Some(body);
    };
    // Resolved on an earlier check; comparing every release each time would eat the rate limit.
    if let Some(before) = before
        && before.notes.as_ref() != Some(&body)
    {
        return before.notes.clone();
    }
    match api.commit_subjects(&range).await {
        Ok(subjects) => {
            let lines: Vec<String> = subjects
                .iter()
                .filter(|s| !s.starts_with("Merge ") && !s.starts_with("Release "))
                .map(|s| format!("- {s}"))
                .collect();
            Some(lines.join("\n")).filter(|l| !l.is_empty())
        }
        Err(e) => {
            tracing::warn!(range, error = %e, "could not list a release's commits");
            Some(body)
        }
    }
}
