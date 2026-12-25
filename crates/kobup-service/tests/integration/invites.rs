use super::*;

struct Server {
    client: Client,
    url: String,
    admin: String,
    pool: kobup_service::DbPool,
}

impl Server {
    async fn new() -> Self {
        let (client, url, admin, pool, _root) = setup_with_pool().await;
        Self {
            client,
            url,
            admin,
            pool,
        }
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        token: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let resp = self
            .client
            .request(method, format!("{}/api/v1{path}", self.url))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn get(&self, path: &str, token: &str) -> (StatusCode, Value) {
        self.call(reqwest::Method::GET, path, token, json!({}))
            .await
    }

    async fn private_app(&self, slug: &str) -> String {
        let project = create_project(&self.client, &self.url, &self.admin, slug, slug).await;
        let id = project["id"].as_str().unwrap().to_string();
        upload_published(
            &self.client,
            &self.url,
            &self.admin,
            &id,
            "stable",
            create_test_apk(&format!("com.test.{slug}"), 1, "1.0"),
        )
        .await;
        sqlx::query("UPDATE projects SET visibility = 'private' WHERE id = ? AND slug != 'kobup'")
            .bind(&id)
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    async fn invite(&self, projects: &[&str]) -> (String, String) {
        let body = json!({"name": "Sam", "projectIds": projects, "expiresInDays": 7});
        let (status, body) = self
            .call(reqwest::Method::POST, "/admin/invites", &self.admin, body)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let token = body["token"].as_str().unwrap().to_string();
        assert!(
            body["url"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/invite/{token}"))
        );
        (body["id"].as_str().unwrap().to_string(), token)
    }

    /// Without credentials: the link is all an invited person has.
    async fn sign_up(&self, token: &str, email: &str, password: &str) -> (StatusCode, Value) {
        let resp = self
            .client
            .post(format!("{}/api/v1/invite/{token}", self.url))
            .json(&json!({"email": email, "password": password}))
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn open(&self, token: &str) -> (StatusCode, Value) {
        let resp = self
            .client
            .get(format!("{}/api/v1/invite/{token}", self.url))
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn slugs(&self, path: &str, token: &str) -> Vec<String> {
        let (status, body) = self.get(path, token).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        let mut slugs: Vec<String> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["slug"].as_str().unwrap().to_string())
            .collect();
        slugs.sort();
        slugs
    }

    async fn user_id(&self, email: &str) -> String {
        sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
            .bind(email)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn device_of(&self, email: &str) -> String {
        let token = format!("device-of-{email}");
        kobup_service::repositories::auth_tokens::create(
            &self.pool,
            &self.user_id(email).await,
            &token,
            "device",
            None,
        )
        .await
        .unwrap();
        token
    }
}

#[tokio::test]
async fn an_invited_person_sees_only_the_apps_they_were_invited_to() {
    let server = Server::new().await;
    server.private_app("kobup").await;
    let one = server.private_app("one").await;
    let two = server.private_app("two").await;
    let secret = server.private_app("secret").await;
    let (_, token) = server.invite(&[&one, &two]).await;

    let (status, invite) = server.open(&token).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = invite["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["one", "two"]);

    let (status, signed_in) = server
        .sign_up(&token, "sam@test.local", "sams-password")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{signed_in}");
    assert_eq!(signed_in["role"], "viewer");
    let session = signed_in["token"].as_str().unwrap();
    let device = server.device_of("sam@test.local").await;

    assert_eq!(
        server.slugs("/admin/projects", session).await,
        ["one", "two"]
    );
    for token in [session, &device] {
        // Kobup itself is always there, to update itself.
        let catalog = server.slugs("/catalog?channel=stable", token).await;
        assert_eq!(catalog, ["kobup", "one", "two"]);
        for (slug, expected) in [("one", StatusCode::OK), ("secret", StatusCode::NOT_FOUND)] {
            for route in ["latest", "versions"] {
                let path = format!("/projects/{slug}/{route}");
                assert_eq!(server.get(&path, token).await.0, expected, "{path}");
            }
        }
    }
    for rest in ["", "/releases", "/ingest/github"] {
        for (id, expected) in [(&one, StatusCode::OK), (&secret, StatusCode::NOT_FOUND)] {
            let path = format!("/admin/projects/{id}{rest}");
            assert_eq!(server.get(&path, session).await.0, expected, "{path}");
        }
    }
    assert_eq!(
        server.get("/admin/invites", session).await.0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn an_invite_works_once() {
    let server = Server::new().await;
    let app = server.private_app("one").await;
    let (id, token) = server.invite(&[&app]).await;

    // None of these use it up.
    for (email, password, expected) in [
        ("sam@test.local", "short", StatusCode::BAD_REQUEST),
        ("not an email", "long-enough", StatusCode::BAD_REQUEST),
        ("admin@test.local", "long-enough", StatusCode::CONFLICT),
    ] {
        let (status, body) = server.sign_up(&token, email, password).await;
        assert_eq!(status, expected, "{email}: {body}");
    }

    let (a, b) = tokio::join!(
        server.sign_up(&token, "a@test.local", "long-enough"),
        server.sign_up(&token, "b@test.local", "long-enough"),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::NOT_FOUND]);
    assert_eq!(server.open(&token).await.0, StatusCode::NOT_FOUND);

    let (_, invites) = server.get("/admin/invites", &server.admin).await;
    assert_eq!(invites[0]["id"], id);
    assert!(
        invites[0]["usedBy"]
            .as_str()
            .unwrap()
            .ends_with("@test.local")
    );

    let winner = invites[0]["usedBy"].as_str().unwrap();
    let path = format!("/admin/users/{}", server.user_id(winner).await);
    server
        .call(reqwest::Method::DELETE, &path, &server.admin, json!({}))
        .await;
    let (status, _) = server.sign_up(&token, "c@test.local", "long-enough").await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "deleting the user revives it"
    );
}

#[tokio::test]
async fn invites_expire_can_be_withdrawn_and_are_validated() {
    let server = Server::new().await;
    let app = server.private_app("one").await;

    let (id, withdrawn) = server.invite(&[&app]).await;
    let path = format!("/admin/invites/{id}");
    let (status, _) = server
        .call(reqwest::Method::DELETE, &path, &server.admin, json!({}))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, expired) = server.invite(&[&app]).await;
    sqlx::query("UPDATE invites SET expires_at = datetime('now', '-1 minute')")
        .execute(&server.pool)
        .await
        .unwrap();
    for token in [withdrawn, expired] {
        assert_eq!(server.open(&token).await.0, StatusCode::NOT_FOUND);
        let (status, _) = server.sign_up(&token, "a@test.local", "long-enough").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    for body in [
        json!({"name": " ", "projectIds": [app], "expiresInDays": 7}),
        json!({"name": "Sam", "projectIds": [], "expiresInDays": 7}),
        json!({"name": "Sam", "projectIds": ["nope"], "expiresInDays": 7}),
        json!({"name": "Sam", "projectIds": [app], "expiresInDays": 0}),
    ] {
        let (status, _) = server
            .call(
                reqwest::Method::POST,
                "/admin/invites",
                &server.admin,
                body.clone(),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn an_admin_can_change_which_apps_someone_sees() {
    let server = Server::new().await;
    let one = server.private_app("one").await;
    let two = server.private_app("two").await;
    let (_, token) = server.invite(&[&one]).await;
    server
        .sign_up(&token, "sam@test.local", "long-enough")
        .await;
    let device = server.device_of("sam@test.local").await;
    let sam = server.user_id("sam@test.local").await;

    for (projects, expected) in [
        (json!([two]), vec!["two"]),
        (json!([]), vec![]),
        (Value::Null, vec!["one", "two"]),
    ] {
        let (status, body) = server
            .call(
                reqwest::Method::PUT,
                &format!("/admin/users/{sam}/projects"),
                &server.admin,
                json!({"projectIds": projects}),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        assert_eq!(server.slugs("/catalog", &device).await, expected);
        let (_, users) = server.get("/admin/users", &server.admin).await;
        let listed = users.as_array().unwrap().iter().find(|u| u["id"] == sam);
        assert_eq!(listed.unwrap()["projectIds"], projects);
    }

    let admin = server.user_id("admin@test.local").await;
    let (status, _) = server
        .call(
            reqwest::Method::PUT,
            &format!("/admin/users/{admin}/projects"),
            &server.admin,
            json!({"projectIds": [one]}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "admins see everything");
}
