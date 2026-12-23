use reqwest::{Client, StatusCode};
use serde::Deserialize;

use crate::http;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub slug: String,
    pub name: String,
    pub package_name: String,
}

#[derive(Debug)]
pub enum InitOutcome {
    Created(Project),
    Existing(Project),
}

pub async fn get_or_create(
    client: &Client,
    server: &str,
    token: &str,
    slug: &str,
    name: &str,
    package_name: &str,
) -> Result<InitOutcome, Box<dyn std::error::Error>> {
    let resp = client
        .post(format!("{server}/api/v1/ci/projects"))
        .header("authorization", http::auth_header(token))
        .json(&serde_json::json!({
            "slug": slug,
            "name": name,
            "packageName": package_name,
        }))
        .send()
        .await?;

    match resp.status() {
        StatusCode::CREATED => Ok(InitOutcome::Created(resp.json().await?)),
        StatusCode::OK => Ok(InitOutcome::Existing(resp.json().await?)),
        StatusCode::UNAUTHORIZED => {
            Err("Token rejected or expired. Run `kobup login` again.".into())
        }
        status => {
            let body = resp.text().await.unwrap_or_default();
            Err(format!("Server error ({status}): {body}").into())
        }
    }
}

pub async fn exists(
    client: &Client,
    server: &str,
    token: &str,
    slug: &str,
) -> reqwest::Result<bool> {
    let resp = client
        .get(format!("{server}/api/v1/ci/projects/{slug}"))
        .header("authorization", http::auth_header(token))
        .send()
        .await?;
    Ok(resp.status().is_success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Path;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::{Value, json};

    async fn serve() -> String {
        let app = Router::new()
            .route(
                "/api/v1/ci/projects",
                post(|headers: HeaderMap, Json(body): Json<Value>| async move {
                    if headers["authorization"] != "Bearer good" {
                        return (StatusCode::UNAUTHORIZED, Json(json!({})));
                    }
                    if body["slug"] == "taken" {
                        let existing =
                            json!({"slug": "taken", "name": "Server", "packageName": "com.server"});
                        return (StatusCode::OK, Json(existing));
                    }
                    (StatusCode::CREATED, Json(body))
                }),
            )
            .route(
                "/api/v1/ci/projects/{slug}",
                get(|Path(slug): Path<String>| async move {
                    if slug == "taken" {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        server
    }

    #[tokio::test]
    async fn init_creates_links_or_asks_for_login() {
        let server = serve().await;
        let client = Client::new();
        let init = |token, slug| get_or_create(&client, &server, token, slug, "Mine", "com.mine");

        match init("good", "new").await.unwrap() {
            InitOutcome::Created(p) => assert_eq!(p.package_name, "com.mine"),
            other => panic!("{other:?}"),
        }
        match init("good", "taken").await.unwrap() {
            InitOutcome::Existing(p) => assert_eq!(p.name, "Server"),
            other => panic!("{other:?}"),
        }
        let err = init("expired", "new").await.unwrap_err().to_string();
        assert!(err.contains("kobup login"), "{err}");
    }

    #[tokio::test]
    async fn exists_looks_up_by_slug() {
        let server = serve().await;
        let client = Client::new();
        for (slug, expected) in [("taken", true), ("new", false)] {
            let found = exists(&client, &server, "good", slug).await.unwrap();
            assert_eq!(found, expected, "{slug}");
        }
    }
}
