use std::sync::Mutex;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode as AxumStatus;
use axum::response::IntoResponse;
use axum::routing::get;

use super::*;

type Files = Vec<(String, Vec<u8>)>;

/// Stands in for api.github.com with one repository, acme/app.
#[derive(Clone, Default)]
struct FakeGithub {
    url: String,
    releases: Arc<Mutex<Vec<Value>>>,
    files: Arc<Mutex<Files>>,
    downloads: Arc<Mutex<Vec<String>>>,
}

impl FakeGithub {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gh = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            ..Default::default()
        };
        let app = axum::Router::new()
            .route(
                "/repos/acme/app/releases",
                get(|State(gh): State<FakeGithub>| async move {
                    axum::Json(gh.releases.lock().unwrap().clone())
                }),
            )
            .route(
                "/repos/acme/app/releases/latest",
                get(|State(gh): State<FakeGithub>| async move {
                    let latest = gh
                        .releases
                        .lock()
                        .unwrap()
                        .iter()
                        .find(|r| r["prerelease"] == false)
                        .cloned();
                    match latest {
                        Some(r) => axum::Json(r).into_response(),
                        None => AxumStatus::NOT_FOUND.into_response(),
                    }
                }),
            )
            .route(
                "/repos/acme/app/compare/{range}",
                get(|Path(range): Path<String>| async move {
                    assert_eq!(range, "v1...v2");
                    axum::Json(json!({"commits": [
                        {"commit": {"message": "Release 1 (1)"}},
                        {"commit": {"message": "Add dark mode\n\nLonger text"}},
                        {"commit": {"message": "Fix the crash on start"}},
                    ]}))
                }),
            )
            .route(
                "/dl/{name}",
                get(
                    |State(gh): State<FakeGithub>, Path(name): Path<String>| async move {
                        gh.downloads.lock().unwrap().push(name.clone());
                        let files = gh.files.lock().unwrap();
                        match files.iter().find(|(n, _)| *n == name) {
                            Some((_, bytes)) => bytes.clone().into_response(),
                            None => AxumStatus::NOT_FOUND.into_response(),
                        }
                    },
                ),
            )
            .with_state(gh.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        gh
    }

    /// Releases are added newest first, as GitHub lists them. The day orders them.
    fn add(&self, tag: &str, day: u32, body: &str, files: Vec<(&str, Vec<u8>)>) {
        let assets: Vec<Value> = files
            .iter()
            .map(|(name, bytes)| {
                json!({
                    "name": name,
                    "url": format!("{}/dl/{name}", self.url),
                    "browser_download_url": format!("{}/dl/{name}", self.url),
                    "size": bytes.len(),
                })
            })
            .collect();
        self.files
            .lock()
            .unwrap()
            .extend(files.into_iter().map(|(n, b)| (n.to_string(), b)));
        self.releases.lock().unwrap().push(json!({
            "tag_name": tag,
            "body": body,
            "draft": false,
            "prerelease": tag.contains("beta"),
            "published_at": format!("2026-01-{day:02}T10:00:00Z"),
            "assets": assets,
        }));
    }

    fn downloaded(&self) -> Vec<String> {
        self.downloads.lock().unwrap().clone()
    }
}

fn apk(code: u32, name: &str) -> Vec<u8> {
    create_test_apk("com.test.gh", code, name)
}

/// Alpine Linux packages are gzipped tarballs that are also named .apk.
fn alpine_package() -> Vec<u8> {
    vec![0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00]
}

struct Server {
    client: Client,
    url: String,
    token: String,
    pool: kobup_service::DbPool,
    root: std::path::PathBuf,
    project_id: String,
}

impl Server {
    async fn new(gh: &FakeGithub) -> Self {
        let gh_url = gh.url.clone();
        let (client, url, token, pool, root) = setup_with(|c| c.github_api_url = gh_url).await;
        let project = create_project(&client, &url, &token, "app", "App").await;
        Self {
            client,
            url,
            token,
            pool,
            root,
            project_id: project["id"].as_str().unwrap().to_string(),
        }
    }

    fn github_url(&self, rest: &str) -> String {
        format!(
            "{}/api/v1/admin/projects/{}/ingest/github{rest}",
            self.url, self.project_id
        )
    }

    async fn try_link(&self, body: Value) -> reqwest::Response {
        post_json(&self.client, self.github_url(""), &self.token, body).await
    }

    async fn link(&self) {
        let resp = self.try_link(json!({"owner": "acme", "repo": "app"})).await;
        assert_eq!(resp.status(), StatusCode::OK, "{:?}", resp.text().await);
    }

    async fn status(&self) -> Value {
        let path = format!("/api/v1/admin/projects/{}/ingest/github", self.project_id);
        self.get(&path, Some(&self.token)).await.1
    }

    async fn settled(&self) {
        for _ in 0..200 {
            if self.status().await["checking"] == false {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the check never finished");
    }

    async fn check_now(&self) {
        self.settled().await;
        let resp = post_json(
            &self.client,
            self.github_url("/sync"),
            &self.token,
            json!({}),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
        self.settled().await;
    }

    async fn get(&self, path: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut req = self.client.get(format!("{}{path}", self.url));
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn versions(&self) -> Vec<Value> {
        let (status, body) = self
            .get("/api/v1/projects/app/versions", Some(&self.token))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body.as_array().unwrap().clone()
    }

    async fn version_id(&self, name: &str) -> String {
        let versions = self.versions().await;
        let version = versions.iter().find(|v| v["versionName"] == name);
        version.expect("version is listed")["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// Asks for a version until the server has it, or says why it cannot.
    async fn download(&self, id: &str) -> (StatusCode, Value) {
        for _ in 0..200 {
            let path = format!("/api/v1/projects/app/versions/{id}?sdkInt=34&abis=arm64-v8a");
            let (status, body) = self.get(&path, Some(&self.token)).await;
            if body["status"] != "fetching" {
                return (status, body);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("version {id} never arrived");
    }

    async fn wait_for_latest(&self) -> Value {
        for _ in 0..200 {
            let (status, body) = self
                .get("/api/v1/projects/app/latest?abis=arm64-v8a", None)
                .await;
            if status == StatusCode::OK {
                return body;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the latest release never arrived");
    }
}

fn names(versions: &[Value]) -> Vec<&str> {
    versions
        .iter()
        .map(|v| v["versionName"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn split_assets_become_one_release_named_as_the_apk_names_itself() {
    let gh = FakeGithub::start().await;
    gh.add(
        "v5",
        5,
        "notes",
        vec![
            (
                "app-arm64-v8a.apk",
                create_test_apk_with_abis("com.test.gh", 5, "5.0", &["arm64-v8a"]),
            ),
            (
                "app-x86_64.apk",
                create_test_apk_with_abis("com.test.gh", 5, "5.0", &["x86_64"]),
            ),
            ("app-linux.tar.gz", b"not an apk".to_vec()),
        ],
    );
    let server = Server::new(&gh).await;
    server.link().await;

    // Devices compare this with what is installed, so the tag would read as an update forever.
    assert_eq!(server.wait_for_latest().await["versionName"], "5.0");
    server.check_now().await;

    let versions = server.versions().await;
    assert_eq!(names(&versions), ["5.0"]);
    assert_eq!(versions[0]["releaseNotes"], "notes");
    assert_eq!(gh.downloaded().len(), 2);
    for (abis, expected) in [
        ("arm64-v8a", "app-arm64-v8a.apk"),
        ("x86_64", "app-x86_64.apk"),
    ] {
        assert_eq!(
            latest_file_name_no_dm(&server.client, &server.url, "app", abis).await,
            expected
        );
    }
}

#[tokio::test]
async fn any_version_in_the_history_can_be_installed() {
    let gh = FakeGithub::start().await;
    gh.add("v4-beta", 4, "four", vec![("4.apk", apk(4, "4-beta"))]);
    gh.add("server-v9", 4, "no app in this one", vec![]);
    gh.add("v3", 3, "three", vec![("3.apk", apk(3, "3"))]);
    gh.add("v2", 2, "two", vec![("2.apk", apk(2, "2"))]);
    gh.add("v1", 1, "one", vec![("1.apk", apk(1, "1"))]);
    let server = Server::new(&gh).await;
    server.link().await;
    assert_eq!(server.wait_for_latest().await["versionCode"], 3);

    let versions = server.versions().await;
    assert_eq!(names(&versions), ["4-beta", "3", "2", "1"]);
    assert_eq!(versions[0]["prerelease"], true);
    assert_eq!(versions[3]["releaseNotes"], "one");
    assert_eq!(versions[3]["publishedAt"], "2026-01-01 10:00:00");
    assert_eq!(gh.downloaded(), ["3.apk"], "only the latest is mirrored");

    let id = server.version_id("1").await;
    let (status, body) = server.download(&id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ready");
    assert_eq!(body["download"]["versionCode"], 1);
    assert_eq!(server.wait_for_latest().await["versionCode"], 3);

    // Retention leaves it long enough to be installed, then history still offers it.
    let storage = LocalStorage::new(&server.root);
    let stored = async || {
        let versions = server.versions().await;
        versions.iter().filter(|v| v["stored"] == true).count()
    };
    kobup_service::retention::prune_old_releases(&server.pool, &storage, 1).await;
    assert_eq!(stored().await, 2);
    sqlx::query("UPDATE releases SET created_at = datetime('now', '-2 days')")
        .execute(&server.pool)
        .await
        .unwrap();
    kobup_service::retention::prune_old_releases(&server.pool, &storage, 1).await;
    assert_eq!(stored().await, 1);
    let versions = server.versions().await;
    assert_eq!(names(&versions), ["4-beta", "3", "2", "1"]);
    assert_eq!(versions[3]["versionCode"], 1);
}

#[tokio::test]
async fn strangers_can_read_a_public_history_but_not_make_the_server_fetch() {
    let gh = FakeGithub::start().await;
    gh.add("v2", 2, "", vec![("2.apk", apk(2, "2"))]);
    gh.add("v1", 1, "", vec![("1.apk", apk(1, "1"))]);
    let server = Server::new(&gh).await;
    server.link().await;
    server.wait_for_latest().await;

    let (status, body) = server.get("/api/v1/projects/app/versions", None).await;
    assert_eq!(
        (status, body.as_array().unwrap().len()),
        (StatusCode::OK, 2)
    );
    for (name, expected) in [("2", StatusCode::OK), ("1", StatusCode::UNAUTHORIZED)] {
        let id = server.version_id(name).await;
        let path = format!("/api/v1/projects/app/versions/{id}");
        assert_eq!(server.get(&path, None).await.0, expected, "version {name}");
    }

    sqlx::query("UPDATE projects SET visibility = 'private'")
        .execute(&server.pool)
        .await
        .unwrap();
    let (status, _) = server.get("/api/v1/projects/app/versions", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_release_already_uploaded_is_matched_to_its_tag() {
    let gh = FakeGithub::start().await;
    gh.add(
        "android-v2.0",
        2,
        "from github",
        vec![("2.apk", apk(2, "2.0"))],
    );
    let server = Server::new(&gh).await;
    upload_published(
        &server.client,
        &server.url,
        &server.token,
        &server.project_id,
        "stable",
        apk(2, "2.0+abc123"),
    )
    .await;
    server.link().await;
    server.check_now().await;

    let versions = server.versions().await;
    assert_eq!(names(&versions), ["2.0+abc123"]);
    assert_eq!(versions[0]["releaseNotes"], "from github");
    assert!(gh.downloaded().is_empty());
}

#[tokio::test]
async fn notes_that_only_link_a_comparison_become_its_commits() {
    let gh = FakeGithub::start().await;
    gh.add(
        "v2",
        2,
        "**Full Changelog**: https://github.com/acme/app/compare/v1...v2",
        vec![("2.apk", apk(2, "2"))],
    );
    let server = Server::new(&gh).await;
    server.link().await;
    server.check_now().await;
    assert_eq!(
        server.versions().await[0]["releaseNotes"],
        "- Fix the crash on start\n- Add dark mode"
    );
}

#[tokio::test]
async fn a_failed_fetch_says_why_and_can_be_retried() {
    let gh = FakeGithub::start().await;
    gh.add("v2", 2, "", vec![("2.apk", apk(2, "2"))]);
    gh.add("v1", 1, "", vec![("1.apk", b"not an apk".to_vec())]);
    let server = Server::new(&gh).await;
    server.link().await;
    server.wait_for_latest().await;

    let id = server.version_id("1").await;
    let (status, body) = server.download(&id).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.as_str().unwrap().contains("invalid APK"), "{body}");

    gh.files.lock().unwrap()[1].1 = apk(1, "1");
    assert_eq!(server.download(&id).await.0, StatusCode::OK);
}

#[tokio::test]
async fn linking_is_validated_and_can_be_undone() {
    let gh = FakeGithub::start().await;
    gh.add("v2", 2, "", vec![("2.apk", apk(2, "2"))]);
    gh.add("v1", 1, "", vec![("1.apk", apk(1, "1"))]);
    let server = Server::new(&gh).await;
    for body in [
        json!({"owner": "acme", "repo": "missing"}),
        json!({"owner": "acme/..", "repo": "app"}),
        json!({"owner": "acme", "repo": "app", "releaseAssetPattern": "("}),
    ] {
        let resp = server.try_link(body.clone()).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{body}");
    }

    server.link().await;
    server.wait_for_latest().await;
    let status = server.status().await;
    assert_eq!(status["source"]["repo"], "app");
    assert_eq!(status["versions"].as_array().unwrap().len(), 2);

    let resp = server
        .client
        .delete(server.github_url(""))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        names(&server.versions().await),
        ["2"],
        "what was fetched stays"
    );
}

#[tokio::test]
async fn uploaded_releases_have_a_history_per_channel() {
    let gh = FakeGithub::start().await;
    let server = Server::new(&gh).await;
    post_json(
        &server.client,
        format!(
            "{}/api/v1/admin/projects/{}/channels",
            server.url, server.project_id
        ),
        &server.token,
        json!({"name": "beta"}),
    )
    .await;
    for (channel, code) in [("stable", 1), ("stable", 2), ("beta", 3)] {
        upload_published(
            &server.client,
            &server.url,
            &server.token,
            &server.project_id,
            channel,
            apk(code, &code.to_string()),
        )
        .await;
    }
    assert_eq!(names(&server.versions().await), ["2", "1"]);
    let (_, beta) = server
        .get("/api/v1/projects/app/versions?channel=beta", None)
        .await;
    assert_eq!(names(beta.as_array().unwrap()), ["3"]);

    let id = server.version_id("1").await;
    let (status, body) = server.download(&id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["download"]["versionCode"], 1);
}

#[tokio::test]
async fn alpine_packages_are_not_taken_for_android_apks() {
    let gh = FakeGithub::start().await;
    gh.add(
        "v3",
        3,
        "",
        vec![
            ("app-android-3.apk", apk(3, "3")),
            ("app-cli_3-r1_aarch64.apk", alpine_package()),
        ],
    );
    gh.add(
        "v2",
        2,
        "",
        vec![
            ("app-cli_2-r1_aarch64.apk", alpine_package()),
            ("app-android-2.apk", apk(2, "2")),
        ],
    );
    gh.add(
        "v1",
        1,
        "",
        vec![("app-cli_1-r1_aarch64.apk", alpine_package())],
    );
    let server = Server::new(&gh).await;
    server.link().await;
    server.settled().await;

    assert_eq!(server.status().await["error"], Value::Null);
    assert_eq!(server.wait_for_latest().await["versionName"], "3");

    let older = server.version_id("2").await;
    let (status, body) = server.download(&older).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["download"]["versionCode"], 2);

    let cli_only = server.version_id("1").await;
    let (status, body) = server.download(&cli_only).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.to_string().contains("no Android APK"), "{body}");
}
