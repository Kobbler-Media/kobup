use kobup_service::{
    AppState, Config, auth, db, github::Github, rate_limit::RateLimiter, storage::LocalStorage,
};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sha2::Digest;
use std::io::Write;
use std::sync::Arc;
use webauthn_authenticator_rs::{WebauthnAuthenticator, softpasskey::SoftPasskey};

#[path = "integration/github.rs"]
mod github;
#[path = "integration/invites.rs"]
mod invites;

/// Build a minimal valid Android binary XML representing an AndroidManifest.xml
/// with the given package name, version code, and version name.
///
/// The binary format follows the Android AXML structure that `axmldecoder` expects:
///   - File header (type=XML, header_size=8, size=total)
///   - StringPool chunk (UTF-8 flag set)
///   - ResourceMap chunk (maps attribute indices to Android resource IDs)
///   - XmlStartNameSpace node
///   - XmlStartElement node (<manifest> with package, versionCode, versionName)
///   - XmlEndElement node
///   - XmlEndNameSpace node
fn build_binary_manifest(package: &str, version_code: u32, version_name: &str) -> Vec<u8> {
    // Strings in order: index 0..6
    // 0: "http://schemas.android.com/apk/res/android"  (namespace URI)
    // 1: "android"  (namespace prefix)
    // 2: "manifest" (element tag)
    // 3: "package"  (attribute name)
    // 4: package    (attribute value - the actual package name)
    // 5: "versionCode" (attribute name)
    // 6: "versionName" (attribute name)
    // 7: version_name  (attribute value)
    let strings: Vec<&str> = vec![
        "http://schemas.android.com/apk/res/android",
        "android",
        "manifest",
        "package",
        package,
        "versionCode",
        "versionName",
        version_name,
    ];

    // Build UTF-8 string pool data
    let mut string_offsets: Vec<u32> = Vec::new();
    let mut string_data: Vec<u8> = Vec::new();
    for s in &strings {
        string_offsets.push(string_data.len() as u32);
        let bytes = s.as_bytes();
        // UTF-8 string format: u16 char_count, u8 byte_count, bytes, null
        // Actually for axmldecoder's UTF-8 parsing: offset+0 = char_len (unused by parser),
        // offset+1 = byte_len, offset+2.. = bytes
        string_data.push(bytes.len() as u8); // charLen (simplified)
        string_data.push(bytes.len() as u8); // byteLen
        string_data.extend_from_slice(bytes);
        string_data.push(0); // null terminator
    }

    // Offsets array
    let mut offsets_bytes: Vec<u8> = Vec::new();
    for off in &string_offsets {
        offsets_bytes.extend_from_slice(&off.to_le_bytes());
    }

    let string_count = strings.len() as u32;
    // StringPool header is 28 bytes (ChunkHeader=8 + 5*u32=20)
    let sp_header_size: u16 = 28;
    let string_start = sp_header_size as u32 + (string_count * 4); // after header + offsets
    let sp_total_size = string_start + string_data.len() as u32;

    let mut string_pool_chunk: Vec<u8> = Vec::new();
    // ChunkHeader: type=0x0001 (StringPool), header_size=28, size=sp_total_size
    string_pool_chunk.extend_from_slice(&0x0001u16.to_le_bytes()); // type
    string_pool_chunk.extend_from_slice(&sp_header_size.to_le_bytes()); // header_size
    string_pool_chunk.extend_from_slice(&sp_total_size.to_le_bytes()); // size
    // StringPoolHeader extra fields
    string_pool_chunk.extend_from_slice(&string_count.to_le_bytes()); // string_count
    string_pool_chunk.extend_from_slice(&0u32.to_le_bytes()); // style_count
    string_pool_chunk.extend_from_slice(&(1u32 << 8).to_le_bytes()); // flags (UTF-8)
    string_pool_chunk.extend_from_slice(&string_start.to_le_bytes()); // string_start
    string_pool_chunk.extend_from_slice(&0u32.to_le_bytes()); // style_start
    // String offsets
    string_pool_chunk.extend_from_slice(&offsets_bytes);
    // String data
    string_pool_chunk.extend_from_slice(&string_data);

    // ResourceMap chunk - maps attribute name string indices to Android resource IDs
    // We have attributes at indices: 3=package, 5=versionCode, 6=versionName
    // The resource map must cover indices 0..max_attr_index+1
    // Resource IDs: 0=none, 1=none, 2=none, 3=package(0x0), 5=versionCode(0x0101021b), 6=versionName(0x0101021c)
    let resource_ids: Vec<u32> = vec![
        0,          // 0: namespace URI (not an attr)
        0,          // 1: namespace prefix (not an attr)
        0,          // 2: element tag (not an attr)
        0,          // 3: "package" - no resource ID needed
        0,          // 4: package value (not an attr name)
        0x0101021b, // 5: "versionCode"
        0x0101021c, // 6: "versionName"
        0,          // 7: version_name value (not an attr name)
    ];
    let rm_header_size: u16 = 8;
    let rm_size = rm_header_size as u32 + (resource_ids.len() as u32 * 4);
    let mut resource_map_chunk: Vec<u8> = Vec::new();
    resource_map_chunk.extend_from_slice(&0x0180u16.to_le_bytes()); // type=XmlResourceMap
    resource_map_chunk.extend_from_slice(&rm_header_size.to_le_bytes());
    resource_map_chunk.extend_from_slice(&rm_size.to_le_bytes());
    for id in &resource_ids {
        resource_map_chunk.extend_from_slice(&id.to_le_bytes());
    }

    // XmlNode helper: each node has XmlNodeHeader (ChunkHeader(8) + line_no(4) + comment(4) = 16)
    let node_header_size: u16 = 16;

    // XmlStartNameSpace: header(16) + prefix(4) + uri(4) = 24
    let mut ns_start: Vec<u8> = Vec::new();
    let ns_start_size: u32 = 24;
    ns_start.extend_from_slice(&0x0100u16.to_le_bytes()); // type=XmlStartNameSpace
    ns_start.extend_from_slice(&node_header_size.to_le_bytes());
    ns_start.extend_from_slice(&ns_start_size.to_le_bytes());
    ns_start.extend_from_slice(&1u32.to_le_bytes()); // line_no
    ns_start.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // comment (-1)
    ns_start.extend_from_slice(&1u32.to_le_bytes()); // prefix = string index 1 ("android")
    ns_start.extend_from_slice(&0u32.to_le_bytes()); // uri = string index 0

    // XmlStartElement: header(16) + XmlAttrExt(20) + attributes(N*20)
    // Attributes: package (string), versionCode (dec), versionName (string)
    let attr_count: u16 = 3;
    let attr_size: u16 = 20; // each attribute is 20 bytes
    let elem_start_size: u32 = 16 + 20 + (attr_count as u32 * attr_size as u32);
    let mut elem_start: Vec<u8> = Vec::new();
    elem_start.extend_from_slice(&0x0102u16.to_le_bytes()); // type=XmlStartElement
    elem_start.extend_from_slice(&node_header_size.to_le_bytes());
    elem_start.extend_from_slice(&elem_start_size.to_le_bytes());
    elem_start.extend_from_slice(&1u32.to_le_bytes()); // line_no
    elem_start.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // comment
    // XmlAttrExt
    elem_start.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // ns (-1 = no namespace for element)
    elem_start.extend_from_slice(&2u32.to_le_bytes()); // name = string index 2 ("manifest")
    elem_start.extend_from_slice(&0u16.to_le_bytes()); // attribute_start (offset from start of attrs)
    elem_start.extend_from_slice(&attr_size.to_le_bytes()); // attribute_size
    elem_start.extend_from_slice(&attr_count.to_le_bytes()); // attribute_count
    elem_start.extend_from_slice(&0u16.to_le_bytes()); // id_index
    elem_start.extend_from_slice(&0u16.to_le_bytes()); // class_index
    elem_start.extend_from_slice(&0u16.to_le_bytes()); // style_index

    // Attribute: package (ns=none, name=3, raw_value=4, typed=string pointing to 4)
    elem_start.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // ns (-1 = no namespace)
    elem_start.extend_from_slice(&3u32.to_le_bytes()); // name = "package"
    elem_start.extend_from_slice(&4u32.to_le_bytes()); // raw_value = string index 4
    // ResourceValue: size=8, res=0, data_type=String(0x03), data=4
    elem_start.extend_from_slice(&8u16.to_le_bytes());
    elem_start.push(0); // res
    elem_start.push(0x03); // data_type = String
    elem_start.extend_from_slice(&4u32.to_le_bytes()); // data = string index 4

    // Attribute: versionCode (ns=android, name=5, typed=Dec)
    elem_start.extend_from_slice(&0u32.to_le_bytes()); // ns = string index 0 (android URI)
    elem_start.extend_from_slice(&5u32.to_le_bytes()); // name = "versionCode"
    elem_start.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // raw_value (-1)
    elem_start.extend_from_slice(&8u16.to_le_bytes());
    elem_start.push(0);
    elem_start.push(0x10); // data_type = Dec
    elem_start.extend_from_slice(&version_code.to_le_bytes());

    // Attribute: versionName (ns=android, name=6, typed=String pointing to 7)
    elem_start.extend_from_slice(&0u32.to_le_bytes()); // ns = string index 0
    elem_start.extend_from_slice(&6u32.to_le_bytes()); // name = "versionName"
    elem_start.extend_from_slice(&7u32.to_le_bytes()); // raw_value = string index 7
    elem_start.extend_from_slice(&8u16.to_le_bytes());
    elem_start.push(0);
    elem_start.push(0x03); // data_type = String
    elem_start.extend_from_slice(&7u32.to_le_bytes()); // data = string index 7

    // XmlEndElement: header(16) + ns(4) + name(4) = 24
    let mut elem_end: Vec<u8> = Vec::new();
    let elem_end_size: u32 = 24;
    elem_end.extend_from_slice(&0x0103u16.to_le_bytes()); // type=XmlEndElement
    elem_end.extend_from_slice(&node_header_size.to_le_bytes());
    elem_end.extend_from_slice(&elem_end_size.to_le_bytes());
    elem_end.extend_from_slice(&1u32.to_le_bytes()); // line_no
    elem_end.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // comment
    elem_end.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // ns
    elem_end.extend_from_slice(&2u32.to_le_bytes()); // name = "manifest"

    // XmlEndNameSpace: header(16) + prefix(4) + uri(4) = 24
    let mut ns_end: Vec<u8> = Vec::new();
    let ns_end_size: u32 = 24;
    ns_end.extend_from_slice(&0x0101u16.to_le_bytes()); // type=XmlEndNameSpace
    ns_end.extend_from_slice(&node_header_size.to_le_bytes());
    ns_end.extend_from_slice(&ns_end_size.to_le_bytes());
    ns_end.extend_from_slice(&1u32.to_le_bytes()); // line_no
    ns_end.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes()); // comment
    ns_end.extend_from_slice(&1u32.to_le_bytes()); // prefix
    ns_end.extend_from_slice(&0u32.to_le_bytes()); // uri

    // Assemble the full document
    let body_size = string_pool_chunk.len()
        + resource_map_chunk.len()
        + ns_start.len()
        + elem_start.len()
        + elem_end.len()
        + ns_end.len();
    let file_header_size: u16 = 8;
    let total_size: u32 = file_header_size as u32 + body_size as u32;

    let mut out: Vec<u8> = Vec::new();
    // File header: type=0x0003 (Xml), header_size=8, size=total
    out.extend_from_slice(&0x0003u16.to_le_bytes());
    out.extend_from_slice(&file_header_size.to_le_bytes());
    out.extend_from_slice(&total_size.to_le_bytes());
    out.extend_from_slice(&string_pool_chunk);
    out.extend_from_slice(&resource_map_chunk);
    out.extend_from_slice(&ns_start);
    out.extend_from_slice(&elem_start);
    out.extend_from_slice(&elem_end);
    out.extend_from_slice(&ns_end);
    out
}

/// Create a minimal valid APK (ZIP containing a binary AndroidManifest.xml).
fn create_test_apk(package: &str, version_code: u32, version_name: &str) -> Vec<u8> {
    create_test_apk_with_abis(package, version_code, version_name, &[])
}

fn create_test_apk_with_abis(
    package: &str,
    version_code: u32,
    version_name: &str,
    abis: &[&str],
) -> Vec<u8> {
    let manifest = build_binary_manifest(package, version_code, version_name);
    let opts = zip::write::SimpleFileOptions::default();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file::<_, ()>("AndroidManifest.xml", opts)
        .unwrap();
    zip.write_all(&manifest).unwrap();
    zip.start_file::<_, ()>("classes.dex", opts).unwrap();
    zip.write_all(b"fake dex").unwrap();
    for abi in abis {
        zip.start_file::<_, ()>(format!("lib/{abi}/libnative.so"), opts)
            .unwrap();
        zip.write_all(abi.repeat(64).as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Helper to create a project and return its ID.
async fn create_project(
    client: &Client,
    base_url: &str,
    token: &str,
    slug: &str,
    name: &str,
) -> Value {
    let resp = client
        .post(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(token)
        .json(&json!({"slug": slug, "name": name}))
        .send()
        .await
        .expect("create project");
    assert!(
        resp.status() == StatusCode::CREATED || resp.status() == StatusCode::OK,
        "create project returned {}",
        resp.status()
    );
    resp.json().await.expect("json")
}

/// Helper to upload an APK to a project and return the upload response.
async fn upload_apk(
    client: &Client,
    base_url: &str,
    token: &str,
    project_id: &str,
    apk_bytes: Vec<u8>,
) -> Value {
    let part = reqwest::multipart::Part::bytes(apk_bytes)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);

    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::CREATED, "upload failed");
    resp.json().await.expect("json")
}

async fn setup() -> (Client, String, String) {
    let (client, base_url, token, _pool, _storage_root) = setup_with_pool().await;
    (client, base_url, token)
}

async fn setup_with_pool() -> (
    Client,
    String,
    String,
    kobup_service::DbPool,
    std::path::PathBuf,
) {
    setup_with(|_| {}).await
}

async fn setup_with(
    configure: impl FnOnce(&mut Config),
) -> (
    Client,
    String,
    String,
    kobup_service::DbPool,
    std::path::PathBuf,
) {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let pool = db::connect("sqlite::memory:").await.expect("connect");
    db::migrate(&pool).await.expect("migrate");

    let password = "test-password-123";
    let hash = auth::hash_password(password).expect("hash");
    let user_id = uuid::Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO users (id, email, password_hash, role) VALUES (?, ?, ?, 'admin')")
        .bind(&user_id)
        .bind("admin@test.local")
        .bind(&hash)
        .execute(&pool)
        .await
        .expect("insert user");

    let tmp = tempfile::tempdir().expect("tempdir");
    let storage_root = tmp.path().to_path_buf();
    let storage = LocalStorage::new(tmp.path());
    storage.ensure_dirs().await.expect("ensure dirs");

    let mut config = Config {
        database_url: "sqlite::memory:".to_string(),
        bind_addr: "127.0.0.1:0".to_string(),
        base_url: "http://localhost".to_string(),
        storage_root: tmp.path().to_string_lossy().to_string(),
        admin_email: "admin@test.local".to_string(),
        admin_bootstrap_password: Some(password.to_string()),
        web_origins: vec![],
        http_max_body_bytes: 500 * 1024 * 1024,
        token_length: 32,
        fcm_service_account_json: None,
        github_token: None,
        github_api_url: "http://127.0.0.1:9".to_string(),
        max_releases_per_channel: 10,
        github_poll_interval_secs: 3600,
        trusted_proxy_hops: 1,
        pin_service_url: "http://127.0.0.1:9".to_string(),
    };
    configure(&mut config);

    let pool_handle = pool.clone();
    let passkeys = kobup_service::passkeys::Passkeys::new(&config).map(Arc::new);
    let config = Arc::new(config);
    let storage = Arc::new(storage);
    let github = Github::new(pool.clone(), storage.clone(), config.clone());
    let state = AppState {
        pool,
        config,
        storage,
        fcm: None,
        login_limiter: Arc::new(RateLimiter::new(5, std::time::Duration::from_secs(60))),
        passkey_limiter: Arc::new(RateLimiter::new(30, std::time::Duration::from_secs(60))),
        passkeys,
        github,
    };

    let app = kobup_service::create_router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let base_url = format!("http://{addr}");

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .ok();
    });

    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client");

    // Login to get admin token
    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": "admin@test.local", "password": password}))
        .send()
        .await
        .expect("login");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.expect("json");
    let token = body["token"].as_str().expect("token").to_string();

    // Keep tempdir alive by leaking it (tests are short-lived)
    std::mem::forget(tmp);

    (client, base_url, token, pool_handle, storage_root)
}

#[tokio::test]
async fn test_health() {
    let (client, base_url, _) = setup().await;

    let resp = client
        .get(format!("{base_url}/health"))
        .send()
        .await
        .expect("health");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn test_login_success() {
    let (client, base_url, _) = setup().await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": "admin@test.local", "password": "test-password-123"}))
        .send()
        .await
        .expect("login");
    assert_eq!(resp.status(), StatusCode::OK);

    let body: Value = resp.json().await.expect("json");
    assert!(body["token"].is_string());
    assert_eq!(body["role"], "admin");
    assert_eq!(body["email"], "admin@test.local");
}

#[tokio::test]
async fn test_login_failure() {
    let (client, base_url, _) = setup().await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": "admin@test.local", "password": "wrong"}))
        .send()
        .await
        .expect("login");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_unauthorized_access() {
    let (client, base_url, _) = setup().await;

    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects"))
        .send()
        .await
        .expect("projects");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_create_project() {
    let (client, base_url, token) = setup().await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .json(&json!({
            "slug": "test-app",
            "name": "Test App",
            "packageName": "com.example.test",
            "description": "A test project"
        }))
        .send()
        .await
        .expect("create project");
    assert_eq!(resp.status(), StatusCode::CREATED);

    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["slug"], "test-app");
    assert_eq!(body["name"], "Test App");
    assert_eq!(body["packageName"], "com.example.test");

    // Verify auto-created stable channel
    let channels = body["channels"].as_array().expect("channels array");
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0]["name"], "stable");
    assert!(channels[0]["isDefault"].as_bool().unwrap());
}

#[tokio::test]
async fn test_create_project_idempotent() {
    let (client, base_url, token) = setup().await;

    let payload = json!({
        "slug": "idempotent-app",
        "name": "Idempotent App",
    });

    let resp1 = client
        .post(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .json(&payload)
        .send()
        .await
        .expect("create 1");
    assert_eq!(resp1.status(), StatusCode::CREATED);
    let body1: Value = resp1.json().await.expect("json");

    let resp2 = client
        .post(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .json(&payload)
        .send()
        .await
        .expect("create 2");
    assert_eq!(resp2.status(), StatusCode::OK);
    let body2: Value = resp2.json().await.expect("json");

    assert_eq!(body1["id"], body2["id"]);
}

#[tokio::test]
async fn test_list_projects() {
    let (client, base_url, token) = setup().await;

    // Create two projects
    for slug in &["list-a", "list-b"] {
        client
            .post(format!("{base_url}/api/v1/admin/projects"))
            .bearer_auth(&token)
            .json(&json!({"slug": slug, "name": slug}))
            .send()
            .await
            .expect("create");
    }

    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list");
    assert_eq!(resp.status(), StatusCode::OK);

    let body: Value = resp.json().await.expect("json");
    let projects = body.as_array().expect("array");
    assert!(projects.len() >= 2);
}

#[tokio::test]
async fn test_catalog() {
    let (client, base_url, token) = setup().await;

    // Create a project (visibility defaults to "public")
    client
        .post(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .json(&json!({"slug": "catalog-app", "name": "Catalog App"}))
        .send()
        .await
        .expect("create");

    // Catalog is a public endpoint, no auth needed
    let resp = client
        .get(format!("{base_url}/api/v1/catalog"))
        .send()
        .await
        .expect("catalog");
    assert_eq!(resp.status(), StatusCode::OK);

    let body: Value = resp.json().await.expect("json");
    let items = body.as_array().expect("array");
    assert!(items.iter().any(|i| i["slug"] == "catalog-app"));
}

/// Upload an APK to a specific channel and publish it.
async fn upload_published(
    client: &Client,
    base_url: &str,
    token: &str,
    project_id: &str,
    channel: &str,
    apk_bytes: Vec<u8>,
) {
    let part = reqwest::multipart::Part::bytes(apk_bytes)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .part("apk", part)
        .text("channel", channel.to_string())
        .text("publish", "true");
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::CREATED, "publish upload failed");
}

/// Fetch the catalog (optionally filtered by channel) and return the item for `slug`.
async fn catalog_item(client: &Client, base_url: &str, channel: Option<&str>, slug: &str) -> Value {
    let url = match channel {
        Some(c) => format!("{base_url}/api/v1/catalog?channel={c}"),
        None => format!("{base_url}/api/v1/catalog"),
    };
    let resp = client.get(url).send().await.expect("catalog");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.expect("json");
    body.as_array()
        .expect("array")
        .iter()
        .find(|i| i["slug"] == slug)
        .cloned()
        .expect("catalog item present")
}

#[tokio::test]
async fn test_catalog_channel_filter() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "chan-catalog", "Chan Catalog").await;
    let project_id = project["id"].as_str().unwrap();

    // Add a "beta" channel alongside the auto-created "stable".
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/channels"
        ))
        .bearer_auth(&token)
        .json(&json!({"name": "beta"}))
        .send()
        .await
        .expect("create beta");
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Publish a lower stable release and a higher beta release.
    upload_published(
        &client,
        &base_url,
        &token,
        project_id,
        "stable",
        create_test_apk("com.test.chan", 1, "1.0.0"),
    )
    .await;
    upload_published(
        &client,
        &base_url,
        &token,
        project_id,
        "beta",
        create_test_apk("com.test.chan", 2, "2.0.0-beta"),
    )
    .await;

    // No channel: newest across all channels wins (beta, vc 2).
    let item = catalog_item(&client, &base_url, None, "chan-catalog").await;
    assert_eq!(item["latestVersion"]["versionName"], "2.0.0-beta");
    assert_eq!(item["latestVersion"]["channel"], "beta");

    // channel=stable: only the stable release, even though beta is newer.
    let item = catalog_item(&client, &base_url, Some("stable"), "chan-catalog").await;
    assert_eq!(item["latestVersion"]["versionName"], "1.0.0");
    assert_eq!(item["latestVersion"]["channel"], "stable");

    // channel=beta: the beta release.
    let item = catalog_item(&client, &base_url, Some("beta"), "chan-catalog").await;
    assert_eq!(item["latestVersion"]["versionName"], "2.0.0-beta");
    assert_eq!(item["latestVersion"]["channel"], "beta");
}

// ---------------------------------------------------------------------------
// Upload + Download flow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_upload_invalid_apk() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "bad-apk", "Bad APK").await;
    let project_id = project["id"].as_str().unwrap();

    // Upload a non-APK file (not a valid ZIP)
    let part = reqwest::multipart::Part::bytes(b"not a zip".to_vec())
        .file_name("garbage.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);

    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_upload_rejects_path_traversal_filename() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "traversal", "Traversal").await;
    let project_id = project["id"].as_str().unwrap();

    let apk_bytes = create_test_apk("com.test.traversal", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk_bytes)
        .file_name("../../x.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);

    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // No release/artifact record should have been created either.
    let resp = client
        .get(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/releases"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list releases");
    let releases: Value = resp.json().await.unwrap();
    assert_eq!(releases.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn test_upload_and_download_apk() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "upload-dl", "Upload DL").await;
    let project_id = project["id"].as_str().unwrap();

    let apk_bytes = create_test_apk("com.test.upload", 1, "1.0.0");
    let upload_resp = upload_apk(&client, &base_url, &token, project_id, apk_bytes.clone()).await;

    // Verify response structure
    assert_eq!(upload_resp["release"]["versionCode"], 1);
    assert_eq!(upload_resp["release"]["versionName"], "1.0.0");
    assert_eq!(upload_resp["artifact"]["packageName"], "com.test.upload");
    assert!(upload_resp["artifact"]["id"].is_string());
    assert!(upload_resp["artifact"]["sha256"].is_string());
    assert!(upload_resp["artifact"]["sizeBytes"].as_i64().unwrap() > 0);

    // List releases and verify the new release appears
    let resp = client
        .get(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/releases"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list releases");
    assert_eq!(resp.status(), StatusCode::OK);
    let releases: Value = resp.json().await.unwrap();
    let releases = releases.as_array().unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0]["versionCode"], 1);

    // Download the artifact
    let artifact_id = upload_resp["artifact"]["id"].as_str().unwrap();
    let resp = client
        .get(format!(
            "{base_url}/api/v1/artifacts/{artifact_id}/download"
        ))
        .send()
        .await
        .expect("download");
    assert_eq!(resp.status(), StatusCode::OK);
    let downloaded = resp.bytes().await.unwrap();
    assert_eq!(downloaded.as_ref(), apk_bytes.as_slice());
}

#[tokio::test]
async fn test_upload_duplicate_version_code() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "dup-vc", "Dup VC").await;
    let project_id = project["id"].as_str().unwrap();

    let apk = create_test_apk("com.test.dup", 42, "1.0.0");
    upload_apk(&client, &base_url, &token, project_id, apk).await;

    // Second upload with same version_code should conflict
    let apk2 = create_test_apk("com.test.dup", 42, "1.0.1");
    let part = reqwest::multipart::Part::bytes(apk2)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .expect("upload 2");
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

// ---------------------------------------------------------------------------
// Release publish flow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_publish_release() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "pub-app", "Pub App").await;
    let project_id = project["id"].as_str().unwrap();

    let apk = create_test_apk("com.test.pub", 1, "1.0.0");
    let upload_resp = upload_apk(&client, &base_url, &token, project_id, apk).await;
    let release_id = upload_resp["release"]["id"].as_str().unwrap();

    // Verify release is NOT published
    assert!(upload_resp["release"]["publishedAt"].is_null());

    // Publish the release
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/releases/{release_id}/publish"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("publish");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert!(body["publishedAt"].is_string());

    // Publishing again should return CONFLICT
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/releases/{release_id}/publish"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("publish again");
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // Verify catalog now shows version info
    let resp = client
        .get(format!("{base_url}/api/v1/catalog"))
        .send()
        .await
        .expect("catalog");
    assert_eq!(resp.status(), StatusCode::OK);
    let catalog: Value = resp.json().await.unwrap();
    let items = catalog.as_array().unwrap();
    let item = items.iter().find(|i| i["slug"] == "pub-app").unwrap();
    assert_eq!(item["latestVersion"]["versionCode"], 1);
    assert_eq!(item["latestVersion"]["versionName"], "1.0.0");
}

// ---------------------------------------------------------------------------
// Device registration + heartbeat
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_device_registration_and_heartbeat() {
    let (client, base_url, token) = setup().await;

    // Register a device
    let resp = client
        .post(format!("{base_url}/api/v1/devices/register"))
        .json(&json!({
            "deviceName": "Test Device",
            "sdkInt": 33,
            "abis": ["arm64-v8a", "armeabi-v7a"],
            "isTv": false,
            "kobupVersion": "0.1.0"
        }))
        .send()
        .await
        .expect("register");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    let device_id = body["deviceId"].as_str().unwrap().to_string();

    // Heartbeat
    let resp = client
        .post(format!("{base_url}/api/v1/devices/{device_id}/heartbeat"))
        .json(&json!({"kobupVersion": "0.1.1"}))
        .send()
        .await
        .expect("heartbeat");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Push token
    let resp = client
        .post(format!("{base_url}/api/v1/devices/{device_id}/push-token"))
        .json(&json!({"token": "fake-fcm-token-abc123"}))
        .send()
        .await
        .expect("push token");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Admin list devices
    let resp = client
        .get(format!("{base_url}/api/v1/admin/devices"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list devices");
    assert_eq!(resp.status(), StatusCode::OK);
    let devices: Value = resp.json().await.unwrap();
    let devices = devices.as_array().unwrap();
    assert!(devices.iter().any(|d| d["id"] == device_id));
    let dev = devices.iter().find(|d| d["id"] == device_id).unwrap();
    assert_eq!(dev["deviceName"], "Test Device");
}

// ---------------------------------------------------------------------------
// Install events
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_install_event() {
    let (client, base_url, _) = setup().await;

    // Register a device first
    let resp = client
        .post(format!("{base_url}/api/v1/devices/register"))
        .json(&json!({"deviceName": "Event Device"}))
        .send()
        .await
        .expect("register");
    let body: Value = resp.json().await.unwrap();
    let device_id = body["deviceId"].as_str().unwrap();

    // Post install event
    let resp = client
        .post(format!(
            "{base_url}/api/v1/devices/{device_id}/install-event"
        ))
        .json(&json!({
            "packageName": "com.example.app",
            "toVersionCode": 5,
            "status": "success"
        }))
        .send()
        .await
        .expect("install event");
    assert_eq!(resp.status(), StatusCode::CREATED);
}

// ---------------------------------------------------------------------------
// CI token auth
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_ci_token_upload() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "ci-app", "CI App").await;
    let project_id = project["id"].as_str().unwrap();

    // Create CI token scoped to project
    let resp = client
        .post(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(&token)
        .json(&json!({"name": "ci-token", "projectId": project_id}))
        .send()
        .await
        .expect("create token");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    let ci_token = body["token"].as_str().unwrap().to_string();

    // Upload via CI endpoint using the token
    let apk = create_test_apk("com.test.ci", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("ci.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/ci-app/release"))
        .bearer_auth(&ci_token)
        .multipart(form)
        .send()
        .await
        .expect("ci upload");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["release"]["sourceType"], "ci");
}

/// Mints a token the way pin_login_cli does: an auth_tokens row with scope="ci",
/// not a project-scoped api_tokens row.
async fn cli_login_token(
    client: &Client,
    base_url: &str,
    pool: &kobup_service::DbPool,
    admin_token: &str,
) -> String {
    let resp = client
        .get(format!("{base_url}/api/v1/admin/me"))
        .bearer_auth(admin_token)
        .send()
        .await
        .expect("me");
    let body: Value = resp.json().await.unwrap();
    let user_id = body["userId"].as_str().unwrap();
    let cli_token = "test-cli-pin-token";
    kobup_service::repositories::auth_tokens::create(pool, user_id, cli_token, "ci", None)
        .await
        .expect("create cli token");
    cli_token.to_string()
}

#[tokio::test]
async fn test_cli_login_token_can_create_and_read_projects() {
    let (client, base_url, admin, pool, _storage_root) = setup_with_pool().await;
    let cli_token = cli_login_token(&client, &base_url, &pool, &admin).await;
    let create = |name: &'static str| {
        client
            .post(format!("{base_url}/api/v1/ci/projects"))
            .bearer_auth(&cli_token)
            .json(&json!({"slug": "from-cli", "name": name, "packageName": "com.test.cli"}))
            .send()
    };

    let resp = create("From CLI").await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = resp.json().await.unwrap();
    assert_eq!(created["packageName"], "com.test.cli");
    assert_eq!(created["channels"][0]["name"], "stable");

    let resp = create("Renamed").await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let existing: Value = resp.json().await.unwrap();
    assert_eq!(existing["id"], created["id"]);
    assert_eq!(existing["name"], "From CLI");

    for (slug, expected) in [
        ("from-cli", StatusCode::OK),
        ("missing", StatusCode::NOT_FOUND),
    ] {
        let resp = client
            .get(format!("{base_url}/api/v1/ci/projects/{slug}"))
            .bearer_auth(&cli_token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "GET {slug}");
    }
}

#[tokio::test]
async fn test_ci_project_routes_respect_token_scope() {
    let (client, base_url, admin) = setup().await;
    let own = create_project(&client, &base_url, &admin, "own", "Own").await;
    create_project(&client, &base_url, &admin, "other", "Other").await;
    let scoped = ci_token_for(&client, &base_url, &admin, own["id"].as_str().unwrap()).await;

    for (token, slug, create, read) in [
        (scoped.as_str(), "own", StatusCode::OK, StatusCode::OK),
        (
            scoped.as_str(),
            "other",
            StatusCode::FORBIDDEN,
            StatusCode::FORBIDDEN,
        ),
        (
            scoped.as_str(),
            "new",
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
        ),
        (
            "bogus",
            "own",
            StatusCode::UNAUTHORIZED,
            StatusCode::UNAUTHORIZED,
        ),
    ] {
        let resp = client
            .post(format!("{base_url}/api/v1/ci/projects"))
            .bearer_auth(token)
            .json(&json!({"slug": slug, "name": slug}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), create, "POST {slug} as {token}");

        let resp = client
            .get(format!("{base_url}/api/v1/ci/projects/{slug}"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), read, "GET {slug} as {token}");
    }
}

#[tokio::test]
async fn test_cli_pin_login_token_can_push() {
    let (client, base_url, token, pool, _storage_root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "pin-cli", "Pin CLI").await;
    let _project_id = project["id"].as_str().unwrap();

    let cli_token = cli_login_token(&client, &base_url, &pool, &token).await;

    let apk = create_test_apk("com.test.pincli", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("pincli.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/pin-cli/release"))
        .bearer_auth(cli_token)
        .multipart(form)
        .send()
        .await
        .expect("ci upload via pin-login token");
    assert_eq!(resp.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn test_ci_token_wrong_project() {
    let (client, base_url, token) = setup().await;

    // Create two projects
    let project_a = create_project(&client, &base_url, &token, "ci-a", "CI A").await;
    let project_a_id = project_a["id"].as_str().unwrap();
    create_project(&client, &base_url, &token, "ci-b", "CI B").await;

    // Create CI token scoped to project A
    let resp = client
        .post(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(&token)
        .json(&json!({"name": "scoped-token", "projectId": project_a_id}))
        .send()
        .await
        .expect("create token");
    let body: Value = resp.json().await.unwrap();
    let ci_token = body["token"].as_str().unwrap().to_string();

    // Try to upload to project B using token scoped to A
    let apk = create_test_apk("com.test.wrong", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("wrong.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/ci-b/release"))
        .bearer_auth(&ci_token)
        .multipart(form)
        .send()
        .await
        .expect("ci upload wrong project");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_push_refresh_rejects_wrong_project_scope() {
    let (client, base_url, token) = setup().await;

    let project_a = create_project(&client, &base_url, &token, "push-a", "Push A").await;
    let project_a_id = project_a["id"].as_str().unwrap();
    create_project(&client, &base_url, &token, "push-b", "Push B").await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(&token)
        .json(&json!({"name": "scoped-token", "projectId": project_a_id}))
        .send()
        .await
        .expect("create token");
    let body: Value = resp.json().await.unwrap();
    let ci_token = body["token"].as_str().unwrap().to_string();

    // Scoped to A, refreshing B is forbidden.
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/push-b/push-refresh"))
        .bearer_auth(&ci_token)
        .send()
        .await
        .expect("push refresh wrong project");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Refreshing its own project still works.
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/push-a/push-refresh"))
        .bearer_auth(&ci_token)
        .send()
        .await
        .expect("push refresh own project");
    assert_eq!(resp.status(), StatusCode::OK);

    // An unknown slug is a 404, not a silent no-op.
    let resp = client
        .post(format!(
            "{base_url}/api/v1/ci/projects/does-not-exist/push-refresh"
        ))
        .bearer_auth(&ci_token)
        .send()
        .await
        .expect("push refresh unknown project");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Token management lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_token_lifecycle() {
    let (client, base_url, token) = setup().await;

    // Create a CI token
    let resp = client
        .post(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(&token)
        .json(&json!({"name": "lifecycle-token"}))
        .send()
        .await
        .expect("create token");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    let token_id = body["id"].as_str().unwrap().to_string();
    let raw_token = body["token"].as_str().unwrap().to_string();

    // List tokens, verify it appears
    let resp = client
        .get(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list tokens");
    assert_eq!(resp.status(), StatusCode::OK);
    let tokens: Value = resp.json().await.unwrap();
    let tokens = tokens.as_array().unwrap();
    assert!(tokens.iter().any(|t| t["id"] == token_id));
    let found = tokens.iter().find(|t| t["id"] == token_id).unwrap();
    assert!(found["revokedAt"].is_null());

    // Verify the token works (CI endpoint needs a project, so use a simpler check:
    // try uploading to a non-existent slug - should get NOT_FOUND, not UNAUTHORIZED)
    let apk = create_test_apk("com.test.lifecycle", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/nonexistent/release"))
        .bearer_auth(&raw_token)
        .multipart(form)
        .send()
        .await
        .expect("ci with valid token");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Revoke the token
    let resp = client
        .delete(format!("{base_url}/api/v1/admin/tokens/{token_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("revoke token");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify revoked token returns UNAUTHORIZED
    let apk2 = create_test_apk("com.test.lifecycle2", 2, "2.0.0");
    let part = reqwest::multipart::Part::bytes(apk2)
        .file_name("test2.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("apk", part);
    let resp = client
        .post(format!("{base_url}/api/v1/ci/projects/nonexistent/release"))
        .bearer_auth(&raw_token)
        .multipart(form)
        .send()
        .await
        .expect("ci with revoked token");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// Channel management
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_channel_crud() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "chan-app", "Chan App").await;
    let project_id = project["id"].as_str().unwrap();

    // Verify auto-created "stable" channel
    let channels = project["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0]["name"], "stable");

    // Create "beta" channel
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/channels"
        ))
        .bearer_auth(&token)
        .json(&json!({"name": "beta"}))
        .send()
        .await
        .expect("create beta");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let beta: Value = resp.json().await.unwrap();
    let beta_id = beta["id"].as_str().unwrap();
    assert_eq!(beta["name"], "beta");
    assert!(!beta["isDefault"].as_bool().unwrap());

    // Fetch project to verify both channels
    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects/{project_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("get project");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    let channels = body["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 2);
    let names: Vec<&str> = channels
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"stable"));
    assert!(names.contains(&"beta"));

    // Delete "beta" channel
    let resp = client
        .delete(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/channels/{beta_id}"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("delete beta");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify only "stable" remains
    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects/{project_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("get project after delete");
    let body: Value = resp.json().await.unwrap();
    let channels = body["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0]["name"], "stable");
}

// ---------------------------------------------------------------------------
// Catalog search
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_catalog_search() {
    let (client, base_url, token) = setup().await;

    create_project(&client, &base_url, &token, "my-app", "My App").await;
    create_project(&client, &base_url, &token, "other-tool", "Other Tool").await;

    // Search for "My"
    let resp = client
        .get(format!("{base_url}/api/v1/catalog?search=My"))
        .send()
        .await
        .expect("search");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    let items = body.as_array().unwrap();
    assert!(items.iter().any(|i| i["slug"] == "my-app"));
    assert!(!items.iter().any(|i| i["slug"] == "other-tool"));

    // Search for "Other"
    let resp = client
        .get(format!("{base_url}/api/v1/catalog?search=Other"))
        .send()
        .await
        .expect("search other");
    let body: Value = resp.json().await.unwrap();
    let items = body.as_array().unwrap();
    assert!(items.iter().any(|i| i["slug"] == "other-tool"));
    assert!(!items.iter().any(|i| i["slug"] == "my-app"));
}

// ---------------------------------------------------------------------------
// Project delete cleanup
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_project_delete() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "del-app", "Del App").await;
    let project_id = project["id"].as_str().unwrap();

    // Upload an APK
    let apk = create_test_apk("com.test.del", 1, "1.0.0");
    upload_apk(&client, &base_url, &token, project_id, apk).await;

    // Delete project
    let resp = client
        .delete(format!("{base_url}/api/v1/admin/projects/{project_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("delete project");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify project is gone from list
    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list projects");
    let body: Value = resp.json().await.unwrap();
    let projects = body.as_array().unwrap();
    assert!(!projects.iter().any(|p| p["id"] == project_id));

    // Verify catalog doesn't include it
    let resp = client
        .get(format!("{base_url}/api/v1/catalog"))
        .send()
        .await
        .expect("catalog");
    let body: Value = resp.json().await.unwrap();
    let items = body.as_array().unwrap();
    assert!(!items.iter().any(|i| i["slug"] == "del-app"));
}

// ---------------------------------------------------------------------------
// Rate limiting
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_login_rate_limiting() {
    let (client, base_url, _) = setup().await;

    // Rate limiter allows 5 requests per window. setup() already used 1
    // (the successful login), so we have 4 remaining before rate limiting.
    // Send 5 attempts: first 4 should get UNAUTHORIZED, 5th should get 429.
    let mut statuses = Vec::new();
    for _ in 0..5 {
        let resp = client
            .post(format!("{base_url}/api/v1/admin/login"))
            .json(&json!({"email": "admin@test.local", "password": "wrong-password"}))
            .send()
            .await
            .expect("login attempt");
        statuses.push(resp.status());
    }

    // First 4 should be UNAUTHORIZED (budget: 5 total minus 1 from setup = 4 left)
    for status in &statuses[..4] {
        assert_eq!(*status, StatusCode::UNAUTHORIZED);
    }
    // 5th attempt (6th overall) should be TOO_MANY_REQUESTS
    assert_eq!(statuses[4], StatusCode::TOO_MANY_REQUESTS);
}

// ---------------------------------------------------------------------------
// Password change
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_change_password() {
    let (client, base_url, token) = setup().await;

    let new_password = "new-secure-password-456";

    // Change password
    let resp = client
        .put(format!("{base_url}/api/v1/admin/me/password"))
        .bearer_auth(&token)
        .json(&json!({
            "currentPassword": "test-password-123",
            "newPassword": new_password
        }))
        .send()
        .await
        .expect("change password");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Login with new password succeeds
    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": "admin@test.local", "password": new_password}))
        .send()
        .await
        .expect("login new");
    assert_eq!(resp.status(), StatusCode::OK);

    // Login with old password fails
    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": "admin@test.local", "password": "test-password-123"}))
        .send()
        .await
        .expect("login old");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_change_password_wrong_current() {
    let (client, base_url, token) = setup().await;

    let resp = client
        .put(format!("{base_url}/api/v1/admin/me/password"))
        .bearer_auth(&token)
        .json(&json!({
            "currentPassword": "wrong-current",
            "newPassword": "doesnt-matter-12345"
        }))
        .send()
        .await
        .expect("change password");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_change_password_too_short() {
    let (client, base_url, token) = setup().await;

    let resp = client
        .put(format!("{base_url}/api/v1/admin/me/password"))
        .bearer_auth(&token)
        .json(&json!({
            "currentPassword": "test-password-123",
            "newPassword": "short"
        }))
        .send()
        .await
        .expect("change password");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------------------
// Upload with auto-publish
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_upload_with_auto_publish() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "auto-pub", "Auto Pub").await;
    let project_id = project["id"].as_str().unwrap();

    let apk = create_test_apk("com.test.autopub", 1, "1.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .part("apk", part)
        .text("publish", "true");

    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    assert!(body["release"]["publishedAt"].is_string());
}

// ---------------------------------------------------------------------------
// Auth: me endpoint and logout
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_me_endpoint() {
    let (client, base_url, token) = setup().await;

    let resp = client
        .get(format!("{base_url}/api/v1/admin/me"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("me");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["email"], "admin@test.local");
    assert_eq!(body["role"], "admin");
    assert!(body["userId"].is_string());
}

#[tokio::test]
async fn test_logout() {
    let (client, base_url, token) = setup().await;

    // Logout
    let resp = client
        .post(format!("{base_url}/api/v1/admin/logout"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("logout");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Token should now be invalid
    let resp = client
        .get(format!("{base_url}/api/v1/admin/me"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("me after logout");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// Latest by slug (public endpoint)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_latest_by_slug() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "latest-app", "Latest App").await;
    let project_id = project["id"].as_str().unwrap();

    // No published release yet
    let resp = client
        .get(format!("{base_url}/api/v1/projects/latest-app/latest"))
        .send()
        .await
        .expect("latest empty");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Upload and publish
    let apk = create_test_apk("com.test.latest", 10, "2.0.0");
    let part = reqwest::multipart::Part::bytes(apk)
        .file_name("test.apk")
        .mime_str("application/vnd.android.package-archive")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .part("apk", part)
        .text("publish", "true");
    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&token)
        .multipart(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Now latest should return the release
    let resp = client
        .get(format!("{base_url}/api/v1/projects/latest-app/latest"))
        .send()
        .await
        .expect("latest");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["versionCode"], 10);
    assert_eq!(body["versionName"], "2.0.0");
    assert_eq!(body["projectSlug"], "latest-app");
    assert!(body["downloadUrl"].is_string());
    assert!(body["sha256"].is_string());
}

#[tokio::test]
async fn test_latest_apk_has_a_fixed_address() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "fixed", "Fixed").await;
    let project_id = project["id"].as_str().unwrap();
    let url = format!("{base_url}/api/v1/projects/fixed/latest/download");

    let empty = client.get(&url).send().await.expect("no release");
    assert_eq!(empty.status(), StatusCode::NOT_FOUND);

    for version in [1, 2] {
        let apk = create_test_apk("com.test.fixed", version, &format!("{version}.0"));
        let uploaded = upload_apk(&client, &base_url, &token, project_id, apk.clone()).await;
        let release_id = uploaded["release"]["id"].as_str().unwrap();
        client
            .post(format!(
                "{base_url}/api/v1/admin/releases/{release_id}/publish"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .expect("publish")
            .error_for_status()
            .expect("published");

        let served = client.get(&url).send().await.expect("latest apk");
        assert_eq!(served.status(), StatusCode::OK);
        assert_eq!(
            served.headers()["content-type"],
            "application/vnd.android.package-archive"
        );
        assert_eq!(served.bytes().await.unwrap(), apk);
    }

    client
        .patch(format!("{base_url}/api/v1/admin/projects/{project_id}"))
        .bearer_auth(&token)
        .json(&json!({ "visibility": "private" }))
        .send()
        .await
        .expect("make private")
        .error_for_status()
        .expect("private");
    let private = client.get(&url).send().await.expect("private");
    assert_eq!(private.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Delete release
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_delete_release() {
    let (client, base_url, token, pool, _storage_root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "del-rel", "Del Rel").await;
    let project_id = project["id"].as_str().unwrap();

    let apk = create_test_apk("com.test.delrel", 1, "1.0.0");
    let upload_resp = upload_apk(&client, &base_url, &token, project_id, apk).await;
    let release_id = upload_resp["release"]["id"].as_str().unwrap();

    // The on-disk path the upload actually wrote to — fetched from the DB rather
    // than reconstructed, so this test doesn't assume the same ID scheme the
    // delete path might (incorrectly) assume.
    let file_path: String =
        sqlx::query_scalar("SELECT file_path_or_object_key FROM artifacts WHERE release_id = ?")
            .bind(release_id)
            .fetch_one(&pool)
            .await
            .expect("artifact row");
    assert!(
        std::path::Path::new(&file_path).exists(),
        "uploaded file should exist before delete"
    );

    // Delete the release
    let resp = client
        .delete(format!("{base_url}/api/v1/admin/releases/{release_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("delete release");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify release is gone
    let resp = client
        .get(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/releases"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("list releases");
    let releases: Value = resp.json().await.unwrap();
    assert!(releases.as_array().unwrap().is_empty());

    // The regression this guards: artifact creation used to mint its own random
    // DB-row ID independent of the one already used for the storage folder, so
    // every delete path silently removed a folder that never existed and the
    // file leaked on disk forever.
    assert!(
        !std::path::Path::new(&file_path).exists(),
        "deleting the release should have removed its artifact file from disk"
    );
}

#[tokio::test]
async fn test_delete_project_removes_artifact_files_from_disk() {
    let (client, base_url, token, pool, _storage_root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "del-proj", "Del Proj").await;
    let project_id = project["id"].as_str().unwrap();

    let apk = create_test_apk("com.test.delproj", 1, "1.0.0");
    let upload_resp = upload_apk(&client, &base_url, &token, project_id, apk).await;
    let release_id = upload_resp["release"]["id"].as_str().unwrap();

    let file_path: String =
        sqlx::query_scalar("SELECT file_path_or_object_key FROM artifacts WHERE release_id = ?")
            .bind(release_id)
            .fetch_one(&pool)
            .await
            .expect("artifact row");
    assert!(std::path::Path::new(&file_path).exists());

    let resp = client
        .delete(format!("{base_url}/api/v1/admin/projects/{project_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("delete project");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    assert!(
        !std::path::Path::new(&file_path).exists(),
        "deleting the project should have removed its artifact file from disk"
    );
}

#[test]
fn apk_metadata_extraction_reads_manifest_abis_and_signing_block() {
    let manifest = build_binary_manifest("com.kobup.example", 42, "1.2.3");
    let signing_block = b"not-a-real-pkcs7-blob".to_vec();

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file::<_, ()>("AndroidManifest.xml", opts)
        .unwrap();
    zip.write_all(&manifest).unwrap();
    zip.start_file::<_, ()>("classes.dex", opts).unwrap();
    zip.write_all(b"fake dex").unwrap();
    for abi in ["arm64-v8a", "x86_64"] {
        zip.start_file::<_, ()>(format!("lib/{abi}/libkobup.so"), opts)
            .unwrap();
        zip.write_all(b"fake so").unwrap();
    }
    zip.start_file::<_, ()>("META-INF/CERT.RSA", opts).unwrap();
    zip.write_all(&signing_block).unwrap();
    let apk = zip.finish().unwrap().into_inner();

    let meta = kobup_service::apk::extract_metadata(&apk).expect("extract_metadata");

    assert_eq!(meta.package_name.as_deref(), Some("com.kobup.example"));
    assert_eq!(meta.version_code, Some(42));
    assert_eq!(meta.version_name.as_deref(), Some("1.2.3"));
    assert_eq!(
        meta.abis,
        vec!["arm64-v8a".to_string(), "x86_64".to_string()]
    );
    assert_eq!(
        meta.signing_fingerprint.as_deref(),
        Some(kobup_service::apk::compute_sha256(&signing_block).as_str())
    );
}

#[tokio::test]
async fn test_pin_login_publishes_to_configured_pin_service() {
    let received: Arc<std::sync::Mutex<Option<(String, Value)>>> = Default::default();
    let sink = received.clone();
    let relay = axum::Router::new().route(
        "/pin/kobup/{pin}",
        axum::routing::put(
            move |axum::extract::Path(pin): axum::extract::Path<String>,
                  axum::Json(body): axum::Json<Value>| async move {
                *sink.lock().unwrap() = Some((pin, body));
                StatusCode::ACCEPTED
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind relay");
    let relay_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, relay).await.ok() });

    let (client, base_url, token, _pool, _root) =
        setup_with(|c| c.pin_service_url = relay_url).await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/pin-login/device"))
        .bearer_auth(&token)
        .json(&json!({"pin": "abcd12", "api_url": "https://updates.example/"}))
        .send()
        .await
        .expect("pin login");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let (pin, body) = received.lock().unwrap().take().expect("relay was called");
    assert_eq!(pin, "ABCD12");
    assert_eq!(body["api_url"], "https://updates.example");
}

// ---------------------------------------------------------------------------
// Dex metadata (.dm) — the baseline profile staged beside the APK
// ---------------------------------------------------------------------------

async fn ci_token_for(client: &Client, base_url: &str, token: &str, project_id: &str) -> String {
    let resp = client
        .post(format!("{base_url}/api/v1/admin/tokens"))
        .bearer_auth(token)
        .json(&json!({"name": "ci", "projectId": project_id}))
        .send()
        .await
        .expect("create token");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: Value = resp.json().await.unwrap();
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn test_dex_metadata_follows_device_sdk() {
    let (client, base_url, token) = setup().await;
    let dm_p = b"profile for 28-30".to_vec();
    let dm_s = b"profile for 31+".to_vec();

    for (slug, via_ci) in [("dm-admin", false), ("dm-ci", true)] {
        let package = format!("com.test.{}", slug.replace('-', "."));
        let project = create_project(&client, &base_url, &token, slug, slug).await;
        let project_id = project["id"].as_str().unwrap();

        let form = reqwest::multipart::Form::new()
            .part(
                "apk",
                reqwest::multipart::Part::bytes(create_test_apk(&package, 3, "3.0.0"))
                    .file_name("app.apk"),
            )
            .part(
                "dm_28",
                reqwest::multipart::Part::bytes(dm_p.clone()).file_name("app.dm"),
            )
            .part(
                "dm_31",
                reqwest::multipart::Part::bytes(dm_s.clone()).file_name("app.dm"),
            )
            .text("publish", "true");
        let (url, bearer) = if via_ci {
            (
                format!("{base_url}/api/v1/ci/projects/{slug}/release"),
                ci_token_for(&client, &base_url, &token, project_id).await,
            )
        } else {
            (
                format!("{base_url}/api/v1/admin/projects/{project_id}/upload"),
                token.clone(),
            )
        };
        let resp = client
            .post(url)
            .bearer_auth(bearer)
            .multipart(form)
            .send()
            .await
            .expect("upload");
        assert_eq!(resp.status(), StatusCode::CREATED, "{slug}: upload failed");

        for latest in [
            format!("{base_url}/api/v1/projects/{slug}/latest"),
            format!("{base_url}/api/v1/packages/{package}/latest"),
        ] {
            for (sdk, expected) in [
                (Some(34), Some((31, &dm_s))),
                (Some(31), Some((31, &dm_s))),
                (Some(30), Some((28, &dm_p))),
                (Some(28), Some((28, &dm_p))),
                (Some(26), None),
                (None, None),
            ] {
                let query = sdk.map(|s| format!("?sdkInt={s}")).unwrap_or_default();
                let body: Value = client
                    .get(format!("{latest}{query}"))
                    .send()
                    .await
                    .expect("latest")
                    .json()
                    .await
                    .expect("json");
                let dm = &body["dexMetadata"];
                let Some((min_api, expected)) = expected else {
                    assert!(
                        dm.is_null(),
                        "{latest} sdk {sdk:?}: expected no .dm, got {dm}"
                    );
                    continue;
                };
                let url = dm["downloadUrl"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{latest} sdk {sdk:?}: no .dm in {body}"));
                assert_eq!(dm["minApi"], min_api);
                assert_eq!(dm["sha256"], kobup_service::apk::compute_sha256(expected));
                assert_eq!(dm["sizeBytes"], expected.len());
                let bytes = client
                    .get(url.replacen("http://localhost", &base_url, 1))
                    .send()
                    .await
                    .expect("dm download")
                    .bytes()
                    .await
                    .unwrap();
                assert_eq!(
                    &bytes[..],
                    &expected[..],
                    "{latest} sdk {sdk:?}: wrong .dm served"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// ABI splits — one release, several APKs, each device gets the smallest it can run
// ---------------------------------------------------------------------------

const ALL_ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];

async fn upload_split_release(
    client: &Client,
    base_url: &str,
    token: &str,
    slug: &str,
    via_ci: bool,
    apks: Vec<(&str, Vec<u8>)>,
) -> reqwest::Response {
    let project = create_project(client, base_url, token, slug, slug).await;
    let project_id = project["id"].as_str().unwrap();
    let mut form = reqwest::multipart::Form::new()
        .text("publish", "true")
        .part(
            "dm_31",
            reqwest::multipart::Part::bytes(b"profile".to_vec()).file_name("app.dm"),
        );
    for (name, bytes) in apks {
        form = form.part(
            "apk",
            reqwest::multipart::Part::bytes(bytes).file_name(name.to_string()),
        );
    }
    let (url, bearer) = if via_ci {
        (
            format!("{base_url}/api/v1/ci/projects/{slug}/release"),
            ci_token_for(client, base_url, token, project_id).await,
        )
    } else {
        (
            format!("{base_url}/api/v1/admin/projects/{project_id}/upload"),
            token.to_string(),
        )
    };
    client
        .post(url)
        .bearer_auth(bearer)
        .multipart(form)
        .send()
        .await
        .expect("upload")
}

async fn latest_file_name(
    client: &Client,
    base_url: &str,
    slug: &str,
    abis: Option<&str>,
) -> Option<String> {
    let mut url = format!("{base_url}/api/v1/projects/{slug}/latest?sdkInt=34");
    if let Some(abis) = abis {
        url.push_str(&format!("&abis={abis}"));
    }
    let resp = client.get(url).send().await.expect("latest");
    if resp.status() == StatusCode::NOT_FOUND {
        return None;
    }
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert!(
        body["dexMetadata"]["downloadUrl"].is_string(),
        "every split carries the profile: {body}"
    );
    let download = client
        .get(
            body["downloadUrl"]
                .as_str()
                .unwrap()
                .replacen("http://localhost", base_url, 1),
        )
        .send()
        .await
        .expect("download");
    assert_eq!(download.status(), StatusCode::OK);
    let disposition = download.headers()[reqwest::header::CONTENT_DISPOSITION]
        .to_str()
        .unwrap()
        .to_string();
    let bytes = download.bytes().await.unwrap();
    assert_eq!(
        body["sha256"],
        kobup_service::apk::compute_sha256(&bytes),
        "served bytes match the advertised hash"
    );
    Some(
        disposition
            .trim_start_matches("attachment; filename=\"")
            .trim_end_matches('"')
            .to_string(),
    )
}

#[tokio::test]
async fn test_split_apks_serve_each_device_its_best_abi() {
    let (client, base_url, token) = setup().await;

    for via_ci in [false, true] {
        for with_universal in [true, false] {
            let slug = format!("split-{via_ci}-{with_universal}");
            let package = format!("com.test.split{via_ci}{with_universal}");
            // The v7a split goes first so upload order can't stand in for preference.
            let mut apks = vec![
                (
                    "app-armeabi-v7a.apk",
                    create_test_apk_with_abis(&package, 7, "7.0", &["armeabi-v7a"]),
                ),
                (
                    "app-arm64-v8a.apk",
                    create_test_apk_with_abis(&package, 7, "7.0", &["arm64-v8a"]),
                ),
                (
                    "app-x86_64.apk",
                    create_test_apk_with_abis(&package, 7, "7.0", &["x86_64"]),
                ),
            ];
            if with_universal {
                apks.push((
                    "app-universal.apk",
                    create_test_apk_with_abis(&package, 7, "7.0", &ALL_ABIS),
                ));
            }
            let resp = upload_split_release(&client, &base_url, &token, &slug, via_ci, apks).await;
            assert_eq!(resp.status(), StatusCode::CREATED, "{slug}");
            let body: Value = resp.json().await.unwrap();
            let artifacts = body["artifacts"].as_array().expect("artifacts array");
            assert_eq!(artifacts.len(), if with_universal { 4 } else { 3 });
            for a in artifacts {
                let expect_universal = a["fileName"] == "app-universal.apk";
                assert_eq!(a["isUniversal"], expect_universal, "{slug}: {a}");
            }
            // Pre-split clients read the single `artifact`; give them the universal APK.
            if with_universal {
                assert_eq!(body["artifact"]["fileName"], "app-universal.apk", "{slug}");
            } else {
                assert!(body["artifact"]["id"].is_string(), "{slug}");
            }

            let universal = with_universal.then(|| "app-universal.apk".to_string());
            for (abis, expected) in [
                (
                    Some("arm64-v8a,armeabi-v7a,armeabi"),
                    Some("app-arm64-v8a.apk".to_string()),
                ),
                (
                    Some("armeabi-v7a,armeabi"),
                    Some("app-armeabi-v7a.apk".to_string()),
                ),
                (
                    Some("x86_64,x86,arm64-v8a"),
                    Some("app-x86_64.apk".to_string()),
                ),
                (Some("x86"), universal.clone()),
                (Some("riscv64"), None),
                (None, universal.clone()),
            ] {
                assert_eq!(
                    latest_file_name(&client, &base_url, &slug, abis).await,
                    expected,
                    "{slug} abis={abis:?}"
                );
            }
        }
    }
}

#[tokio::test]
async fn test_split_apks_must_agree() {
    let (client, base_url, token) = setup().await;
    let arm = |pkg: &str, vc| create_test_apk_with_abis(pkg, vc, "1.0", &["arm64-v8a"]);
    let x86 = |pkg: &str, vc| create_test_apk_with_abis(pkg, vc, "1.0", &["x86_64"]);

    for (slug, apks) in [
        (
            "disagree-vc",
            vec![("a.apk", arm("com.a", 1)), ("b.apk", x86("com.a", 2))],
        ),
        (
            "disagree-pkg",
            vec![("a.apk", arm("com.a", 1)), ("b.apk", x86("com.b", 1))],
        ),
    ] {
        let resp = upload_split_release(&client, &base_url, &token, slug, true, apks).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{slug}");
        let latest = client
            .get(format!("{base_url}/api/v1/projects/{slug}/latest"))
            .send()
            .await
            .unwrap();
        assert_eq!(
            latest.status(),
            StatusCode::NOT_FOUND,
            "{slug}: nothing stored"
        );
    }
}

async fn latest_file_name_no_dm(client: &Client, base_url: &str, slug: &str, abis: &str) -> String {
    let body: Value = client
        .get(format!(
            "{base_url}/api/v1/projects/{slug}/latest?abis={abis}"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = body["artifactId"].as_str().unwrap();
    let artifact = client
        .get(format!("{base_url}/api/v1/artifacts/{id}/download"))
        .send()
        .await
        .unwrap();
    artifact.headers()[reqwest::header::CONTENT_DISPOSITION]
        .to_str()
        .unwrap()
        .trim_start_matches("attachment; filename=\"")
        .trim_end_matches('"')
        .to_string()
}

// ---------------------------------------------------------------------------
// Roles: viewers can browse and authorise their own devices, nothing else
// ---------------------------------------------------------------------------

async fn login_as(client: &Client, base_url: &str, email: &str, password: &str) -> String {
    let resp = client
        .post(format!("{base_url}/api/v1/admin/login"))
        .json(&json!({"email": email, "password": password}))
        .send()
        .await
        .expect("login");
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    body["token"].as_str().unwrap().to_string()
}

async fn create_viewer(client: &Client, base_url: &str, admin_token: &str) -> String {
    let resp = client
        .post(format!("{base_url}/api/v1/admin/users"))
        .bearer_auth(admin_token)
        .json(&json!({"email": "viewer@test.local", "password": "viewer-pass-1", "role": "viewer"}))
        .send()
        .await
        .expect("create viewer");
    assert_eq!(resp.status(), StatusCode::CREATED);
    login_as(client, base_url, "viewer@test.local", "viewer-pass-1").await
}

#[tokio::test]
async fn test_viewer_can_read_but_not_write() {
    let (client, base_url, admin) = setup().await;
    let project = create_project(&client, &base_url, &admin, "viewer-app", "Viewer App").await;
    let project_id = project["id"].as_str().unwrap();
    let viewer = create_viewer(&client, &base_url, &admin).await;

    let resp = client
        .get(format!("{base_url}/api/v1/admin/me"))
        .bearer_auth(&viewer)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.json::<Value>().await.unwrap()["role"], "viewer");

    for path in [
        "/api/v1/admin/projects".to_string(),
        format!("/api/v1/admin/projects/{project_id}"),
        format!("/api/v1/admin/projects/{project_id}/releases"),
    ] {
        let resp = client
            .get(format!("{base_url}{path}"))
            .bearer_auth(&viewer)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "GET {path}");
    }

    let forbidden: Vec<(reqwest::Method, String, Value)> = vec![
        (
            reqwest::Method::POST,
            "/api/v1/admin/projects".into(),
            json!({"slug": "x", "name": "x"}),
        ),
        (
            reqwest::Method::PATCH,
            format!("/api/v1/admin/projects/{project_id}"),
            json!({"name": "x"}),
        ),
        (
            reqwest::Method::DELETE,
            format!("/api/v1/admin/projects/{project_id}"),
            json!({}),
        ),
        (
            reqwest::Method::POST,
            format!("/api/v1/admin/projects/{project_id}/channels"),
            json!({"name": "beta"}),
        ),
        (
            reqwest::Method::POST,
            format!("/api/v1/admin/projects/{project_id}/ingest/github"),
            json!({}),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/admin/releases/nope/publish".into(),
            json!({}),
        ),
        (
            reqwest::Method::DELETE,
            "/api/v1/admin/releases/nope".into(),
            json!({}),
        ),
        (
            reqwest::Method::GET,
            "/api/v1/admin/devices".into(),
            json!({}),
        ),
        (
            reqwest::Method::GET,
            "/api/v1/admin/tokens".into(),
            json!({}),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/admin/tokens".into(),
            json!({"name": "x"}),
        ),
        (
            reqwest::Method::GET,
            "/api/v1/admin/users".into(),
            json!({}),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/admin/users".into(),
            json!({"email": "a@b.c", "password": "password1", "role": "admin"}),
        ),
        (
            reqwest::Method::PUT,
            "/api/v1/admin/users/nope/password".into(),
            json!({"password": "password1"}),
        ),
        (
            reqwest::Method::DELETE,
            "/api/v1/admin/users/nope".into(),
            json!({}),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/admin/pin-login/cli".into(),
            json!({"pin": "ABCD12", "api_url": "http://x"}),
        ),
        (
            reqwest::Method::POST,
            "/api/v1/admin/push-refresh".into(),
            json!({}),
        ),
    ];
    for (method, path, body) in forbidden {
        let resp = client
            .request(method.clone(), format!("{base_url}{path}"))
            .bearer_auth(&viewer)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{method} {path}");
    }

    let resp = client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{project_id}/upload"
        ))
        .bearer_auth(&viewer)
        .multipart(reqwest::multipart::Form::new().text("channel", "stable"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN, "upload");
}

#[tokio::test]
async fn test_a_mistyped_pin_is_reported_as_one() {
    let relay = axum::Router::new().route(
        "/pin/kobup/{pin}",
        axum::routing::put(
            |axum::extract::Path(pin): axum::extract::Path<String>| async move {
                match pin.as_str() {
                    "SHORT" => StatusCode::BAD_REQUEST,
                    "UNKNOWN123" => StatusCode::NOT_FOUND,
                    _ => StatusCode::CONFLICT,
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind relay");
    let relay_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, relay).await.ok() });
    let (client, base_url, admin, _pool, _root) =
        setup_with(|c| c.pin_service_url = relay_url).await;

    for (pin, expected) in [
        ("short", StatusCode::NOT_FOUND),
        ("unknown123", StatusCode::NOT_FOUND),
        ("used123456", StatusCode::CONFLICT),
    ] {
        let resp = client
            .post(format!("{base_url}/api/v1/admin/pin-login/device"))
            .bearer_auth(&admin)
            .json(&json!({"pin": pin, "api_url": "https://updates.example"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "{pin}");
    }
}

#[tokio::test]
async fn test_viewer_can_authorise_their_own_device() {
    let received: Arc<std::sync::Mutex<Option<Value>>> = Default::default();
    let sink = received.clone();
    let relay = axum::Router::new().route(
        "/pin/kobup/{pin}",
        axum::routing::put(move |axum::Json(body): axum::Json<Value>| async move {
            *sink.lock().unwrap() = Some(body);
            StatusCode::ACCEPTED
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind relay");
    let relay_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, relay).await.ok() });

    let (client, base_url, admin, pool, _root) =
        setup_with(|c| c.pin_service_url = relay_url).await;
    let viewer = create_viewer(&client, &base_url, &admin).await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/pin-login/device"))
        .bearer_auth(&viewer)
        .json(&json!({"pin": "abcd12", "api_url": "https://updates.example"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let body = received.lock().unwrap().take().expect("relay was called");
    let device_token = body["token"].as_str().unwrap();
    let owner: String = sqlx::query_scalar(
        "SELECT u.email FROM auth_tokens t JOIN users u ON u.id = t.user_id WHERE t.scope = 'device'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owner, "viewer@test.local");

    let resp = client
        .get(format!("{base_url}/api/v1/admin/projects"))
        .bearer_auth(device_token)
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "device tokens never open a web session"
    );

    let approve = |path: &'static str, token: String| {
        client
            .post(format!("{base_url}/api/v1/admin/pin-login/{path}"))
            .bearer_auth(token)
            .json(&json!({"pin": "abcd34", "api_url": "https://updates.example"}))
            .send()
    };
    let resp = approve("device", device_token.to_string()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT, "from a paired phone");
    let approved = received.lock().unwrap().take().expect("relay was called");
    let owners: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT u.email FROM auth_tokens t JOIN users u ON u.id = t.user_id WHERE t.scope = 'device'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(owners, ["viewer@test.local"]);
    let resp = client
        .get(format!("{base_url}/api/v1/catalog"))
        .bearer_auth(approved["token"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    for (path, token) in [
        ("cli", device_token.to_string()),
        ("device", "not-a-token".to_string()),
    ] {
        let resp = approve(path, token).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn test_create_user_rejects_unknown_role() {
    let (client, base_url, admin) = setup().await;

    let resp = client
        .post(format!("{base_url}/api/v1/admin/users"))
        .bearer_auth(&admin)
        .json(&json!({"email": "x@test.local", "password": "password1", "role": "superuser"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------------------
// Project icons — fixtures are built by tests/fixtures/icon-app/build.sh
// ---------------------------------------------------------------------------

const ICON_V1: &[u8] = include_bytes!("fixtures/icon-v1.apk");
const ICON_V2: &[u8] = include_bytes!("fixtures/icon-v2.apk");
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255, 255, 255];
const MAGENTA: [u8; 3] = [255, 0, 255];

fn pixel(png: &[u8], x: u32, y: u32) -> [u8; 3] {
    let image = resvg::tiny_skia::Pixmap::decode_png(png).expect("png");
    assert_eq!((image.width(), image.height()), (256, 256));
    let p = image.pixel(x, y).unwrap().demultiply();
    [p.red(), p.green(), p.blue()]
}

#[test]
fn launcher_icons_render_from_their_layers() {
    let render = |apk| kobup_service::apk_icon::extract(std::io::Cursor::new(apk)).expect("icon");

    // A gradient and a framework colour inside a translated group, over a day-mode colour.
    let vector = render(ICON_V1);
    for (x, y, colour) in [(10, 10, RED), (90, 128, BLUE), (160, 128, WHITE)] {
        assert_eq!(pixel(&vector, x, y), colour, "v1 at {x},{y}");
    }

    // An inset bitmap over a shape.
    let bitmap = render(ICON_V2);
    for (x, y, colour) in [(10, 10, GREEN), (128, 128, MAGENTA)] {
        assert_eq!(pixel(&bitmap, x, y), colour, "v2 at {x},{y}");
    }
}

#[test]
fn apk_without_an_icon_is_an_error_not_a_panic() {
    for apk in [
        create_test_apk("com.example.app", 1, "1.0"),
        b"not a zip".to_vec(),
        ICON_V1[..ICON_V1.len() / 2].to_vec(),
    ] {
        assert!(kobup_service::apk_icon::extract(std::io::Cursor::new(apk)).is_err());
    }
}

async fn project_icon(client: &Client, base_url: &str, token: &str, id: &str) -> Option<Vec<u8>> {
    let project: Value = client
        .get(format!("{base_url}/api/v1/admin/projects/{id}"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let url = project["iconUrl"].as_str()?;
    let resp = client.get(format!("{base_url}{url}")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    Some(resp.bytes().await.unwrap().to_vec())
}

#[tokio::test]
async fn project_icon_follows_the_published_apk_until_one_is_uploaded() {
    let (client, base_url, token) = setup().await;
    let project = create_project(&client, &base_url, &token, "icons", "Icons").await;
    let id = project["id"].as_str().unwrap();
    let icon = async || project_icon(&client, &base_url, &token, id).await;
    let publish = async |upload: Value| {
        let release = upload["release"]["id"].as_str().unwrap().to_string();
        let resp = client
            .post(format!(
                "{base_url}/api/v1/admin/releases/{release}/publish"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    };

    assert!(icon().await.is_none());

    let v1 = upload_apk(&client, &base_url, &token, id, ICON_V1.to_vec()).await;
    assert_eq!(pixel(&icon().await.unwrap(), 10, 10), RED);
    publish(v1).await;

    let v2 = upload_apk(&client, &base_url, &token, id, ICON_V2.to_vec()).await;
    assert_eq!(pixel(&icon().await.unwrap(), 10, 10), RED, "v2 is a draft");
    publish(v2).await;
    assert_eq!(pixel(&icon().await.unwrap(), 10, 10), GREEN);

    let icon_endpoint = format!("{base_url}/api/v1/admin/projects/{id}/icon");
    let resp = client
        .post(&icon_endpoint)
        .bearer_auth(&token)
        .body("custom icon")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    let v3 = create_test_apk("com.example.icon", 3, "3.0");
    upload_apk(&client, &base_url, &token, id, v3).await;
    assert_eq!(icon().await.unwrap(), b"custom icon");

    let resp = client
        .delete(&icon_endpoint)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(pixel(&icon().await.unwrap(), 10, 10), GREEN);
}

#[tokio::test]
async fn icons_are_backfilled_for_existing_projects() {
    let (client, base_url, token, pool, storage_root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "old", "Old").await;
    let id = project["id"].as_str().unwrap();
    upload_apk(&client, &base_url, &token, id, ICON_V1.to_vec()).await;
    kobup_service::repositories::projects::clear_icon(&pool, id)
        .await
        .unwrap();
    assert!(project_icon(&client, &base_url, &token, id).await.is_none());

    kobup_service::project_icons::backfill(&pool, &LocalStorage::new(storage_root)).await;

    assert!(project_icon(&client, &base_url, &token, id).await.is_some());
}

// ---------------------------------------------------------------------------
// Share links
// ---------------------------------------------------------------------------

#[tokio::test]
async fn share_link_opens_the_latest_release_without_a_login() {
    let (client, base_url, token, pool, _root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "shared", "Shared App").await;
    let id = project["id"].as_str().unwrap();
    let links = format!("{base_url}/api/v1/admin/projects/{id}/share-links");
    let create = async |body: Value| {
        client
            .post(&links)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .unwrap()
    };
    let open = async |share: &str| {
        client
            .get(format!("{base_url}/api/v1/share/{share}"))
            .send()
            .await
            .unwrap()
    };

    let resp = create(json!({"name": "Mum", "channel": "stable", "expiresInDays": 7})).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = resp.json().await.unwrap();
    let share = created["token"].as_str().unwrap();

    let page: Value = open(share).await.json().await.unwrap();
    assert_eq!(page["name"], "Shared App");
    assert!(page["release"].is_null());

    upload_apk(&client, &base_url, &token, id, ICON_V1.to_vec()).await;
    let page: Value = open(share).await.json().await.unwrap();
    assert!(page["release"].is_null(), "drafts stay private");

    sqlx::query("UPDATE releases SET published_at = datetime('now')")
        .execute(&pool)
        .await
        .unwrap();
    let page: Value = open(share).await.json().await.unwrap();
    assert_eq!(page["release"]["versionName"], "1.0");
    let download = page["release"]["downloads"][0]["url"].as_str().unwrap();
    let download = download.replace("http://localhost", &base_url);
    let apk = client.get(download).send().await.unwrap();
    assert_eq!(apk.bytes().await.unwrap(), ICON_V1);

    let listed: Value = client
        .get(&links)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed[0]["name"], "Mum");
    assert_eq!(listed[0]["channel"], "stable");
    assert!(listed[0]["lastUsedAt"].is_string());
    assert!(!listed.to_string().contains(share), "tokens are shown once");

    sqlx::query("UPDATE share_links SET expires_at = datetime('now', '-1 minute')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(open(share).await.status(), StatusCode::NOT_FOUND);

    let resp = create(json!({"name": "Forever", "channel": "stable"})).await;
    let created: Value = resp.json().await.unwrap();
    let share = created["token"].as_str().unwrap();
    assert_eq!(open(share).await.status(), StatusCode::OK);
    let link = created["id"].as_str().unwrap();
    let resp = client
        .delete(format!("{base_url}/api/v1/admin/share-links/{link}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(open(share).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn share_links_are_for_admins_and_validated() {
    let (client, base_url, token) = setup().await;
    let viewer = create_viewer(&client, &base_url, &token).await;
    let project = create_project(&client, &base_url, &token, "one", "One").await;
    let id = project["id"].as_str().unwrap();

    for (auth, body, expected) in [
        (
            &viewer,
            json!({"name": "x", "channel": "stable"}),
            StatusCode::FORBIDDEN,
        ),
        (
            &token,
            json!({"name": " ", "channel": "stable"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            &token,
            json!({"name": "x", "channel": "nightly"}),
            StatusCode::NOT_FOUND,
        ),
        (
            &token,
            json!({"name": "x", "channel": "stable", "expiresInDays": 0}),
            StatusCode::BAD_REQUEST,
        ),
        (
            &token,
            json!({"name": "x", "channel": "stable", "versionCode": 9}),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let resp = client
            .post(format!("{base_url}/api/v1/admin/projects/{id}/share-links"))
            .bearer_auth(auth)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "{body}");
    }
}

async fn share(
    client: &Client,
    base_url: &str,
    token: &str,
    project: &Value,
    body: Value,
) -> Value {
    let id = project["id"].as_str().unwrap();
    let resp = client
        .post(format!("{base_url}/api/v1/admin/projects/{id}/share-links"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED, "{body}");
    resp.json().await.unwrap()
}

async fn join(
    client: &Client,
    base_url: &str,
    link: &Value,
    guest: Option<&str>,
) -> reqwest::Response {
    let share = link["token"].as_str().unwrap();
    let mut req = client.post(format!("{base_url}/api/v1/share/{share}/join"));
    if let Some(guest) = guest {
        req = req.bearer_auth(guest);
    }
    req.send().await.unwrap()
}

async fn catalog_versions(client: &Client, base_url: &str, token: &str) -> Vec<(String, i64)> {
    let items: Vec<Value> = client
        .get(format!("{base_url}/api/v1/catalog?channel=stable"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    items
        .iter()
        .map(|i| {
            (
                i["slug"].as_str().unwrap().to_string(),
                i["latestVersion"]["versionCode"].as_i64().unwrap_or(0),
            )
        })
        .collect()
}

#[tokio::test]
async fn share_link_for_one_version_stays_on_it_and_outlives_retention() {
    let (client, base_url, token, pool, root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "pinned", "Pinned").await;
    let id = project["id"].as_str().unwrap();
    for code in 1..=3 {
        let apk = create_test_apk("com.pinned", code, &format!("{code}.0"));
        upload_published(&client, &base_url, &token, id, "stable", apk).await;
    }
    let one = json!({"name": "Bug report", "channel": "stable", "versionCode": 1});
    let link = share(&client, &base_url, &token, &project, one).await;
    let open = async || -> Value {
        let share = link["token"].as_str().unwrap();
        let url = format!("{base_url}/api/v1/share/{share}");
        client.get(url).send().await.unwrap().json().await.unwrap()
    };

    let page = open().await;
    assert_eq!(page["release"]["versionName"], "1.0");
    assert_eq!(page["updates"], false);
    assert_eq!(
        join(&client, &base_url, &link, None).await.status(),
        StatusCode::CONFLICT
    );

    let storage = LocalStorage::new(&root);
    let versions = async || -> Vec<i64> {
        sqlx::query_scalar("SELECT version_code FROM releases ORDER BY version_code")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    kobup_service::retention::prune_old_releases(&pool, &storage, 1).await;
    assert_eq!(versions().await, [1, 3]);
    assert_eq!(open().await["release"]["versionName"], "1.0");

    sqlx::query("UPDATE share_links SET expires_at = datetime('now', '-1 minute')")
        .execute(&pool)
        .await
        .unwrap();
    kobup_service::retention::prune_old_releases(&pool, &storage, 1).await;
    assert_eq!(versions().await, [3]);
}

#[tokio::test]
async fn guests_follow_only_what_was_shared_until_the_link_goes() {
    let (client, base_url, token, pool, _root) = setup_with_pool().await;
    let mut projects = Vec::new();
    for slug in ["kobup", "first", "second", "secret"] {
        let project = create_project(&client, &base_url, &token, slug, slug).await;
        let id = project["id"].as_str().unwrap();
        let apk = create_test_apk(&format!("com.{slug}"), 1, "1.0");
        upload_published(&client, &base_url, &token, id, "stable", apk).await;
        projects.push(project);
    }
    let first = &projects[1];
    let first_id = first["id"].as_str().unwrap();
    client
        .post(format!(
            "{base_url}/api/v1/admin/projects/{first_id}/channels"
        ))
        .bearer_auth(&token)
        .json(&json!({"name": "beta"}))
        .send()
        .await
        .unwrap();
    let beta = create_test_apk("com.first", 2, "2.0-beta");
    upload_published(&client, &base_url, &token, first_id, "beta", beta).await;
    // A link reaches its app even when the public catalog does not list it.
    sqlx::query("UPDATE projects SET visibility = 'private' WHERE slug = 'first'")
        .execute(&pool)
        .await
        .unwrap();

    let link = share(
        &client,
        &base_url,
        &token,
        first,
        json!({"name": "a", "channel": "beta"}),
    )
    .await;
    let resp = join(&client, &base_url, &link, None).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let joined: Value = resp.json().await.unwrap();
    let guest = joined["token"].as_str().unwrap();

    let app = |slug: &str, code: i64| (slug.to_string(), code);
    assert_eq!(
        catalog_versions(&client, &base_url, guest).await,
        [app("first", 2), app("kobup", 1)]
    );
    let latest: Value = client
        .get(format!(
            "{base_url}/api/v1/projects/first/latest?channel=stable"
        ))
        .bearer_auth(guest)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(latest["versionCode"], 2, "the link decides the channel");

    let more = share(
        &client,
        &base_url,
        &token,
        &projects[2],
        json!({"name": "b", "channel": "stable"}),
    )
    .await;
    let resp = join(&client, &base_url, &more, Some(guest)).await;
    let joined: Value = resp.json().await.unwrap();
    assert_eq!(
        joined["token"], guest,
        "a second link adds to the same guest"
    );
    assert_eq!(
        catalog_versions(&client, &base_url, guest).await,
        [app("first", 2), app("kobup", 1), app("second", 1)]
    );

    let listed: Value = client
        .get(format!(
            "{base_url}/api/v1/admin/projects/{first_id}/share-links"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed[0]["devices"], 1);

    for (auth, path) in [
        (guest, format!("projects/{first_id}/share-links")),
        (guest, "projects".to_string()),
    ] {
        let resp = client
            .get(format!("{base_url}/api/v1/admin/{path}"))
            .bearer_auth(auth)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{path}");
    }

    let id = link["id"].as_str().unwrap();
    client
        .delete(format!("{base_url}/api/v1/admin/share-links/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    sqlx::query("UPDATE share_links SET expires_at = datetime('now', '-1 minute')")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        catalog_versions(&client, &base_url, guest).await,
        [app("kobup", 1)]
    );
    assert_eq!(
        join(&client, &base_url, &more, None).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn only_an_admins_device_can_share() {
    let (client, base_url, token, pool, _root) =
        setup_with(|c| c.web_origins = vec!["https://apps.example.com".to_string()]).await;
    create_viewer(&client, &base_url, &token).await;
    let project = create_project(&client, &base_url, &token, "app", "App").await;
    let id = project["id"].as_str().unwrap();
    let links = format!("{base_url}/api/v1/admin/projects/{id}/share-links");

    for (role, expected) in [
        ("admin", StatusCode::CREATED),
        ("viewer", StatusCode::FORBIDDEN),
    ] {
        let user: String = sqlx::query_scalar("SELECT id FROM users WHERE role = ?")
            .bind(role)
            .fetch_one(&pool)
            .await
            .unwrap();
        let device = format!("{role}-device");
        kobup_service::repositories::auth_tokens::create(&pool, &user, &device, "device", None)
            .await
            .unwrap();
        let resp = client
            .post(&links)
            .bearer_auth(&device)
            .json(&json!({"name": "x", "channel": "stable"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "{role}");
        if expected != StatusCode::CREATED {
            continue;
        }
        let link: Value = resp.json().await.unwrap();
        let share = link["token"].as_str().unwrap();
        assert_eq!(
            link["url"],
            format!("https://apps.example.com/share/{share}")
        );

        let listed = client
            .get(&links)
            .bearer_auth(&device)
            .send()
            .await
            .unwrap();
        assert_eq!(listed.status(), StatusCode::OK);
        let link_id = link["id"].as_str().unwrap();
        let removed = client
            .delete(format!("{base_url}/api/v1/admin/share-links/{link_id}"))
            .bearer_auth(&device)
            .send()
            .await
            .unwrap();
        assert_eq!(removed.status(), StatusCode::NO_CONTENT);
        let projects = client
            .get(format!("{base_url}/api/v1/admin/projects"))
            .bearer_auth(&device)
            .send()
            .await
            .unwrap();
        assert_eq!(
            projects.status(),
            StatusCode::UNAUTHORIZED,
            "nothing else opens up"
        );
    }
}

async fn device_token(pool: &kobup_service::DbPool, token: &str) {
    let user: String = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin'")
        .fetch_one(pool)
        .await
        .unwrap();
    let soon = (chrono::Utc::now() + chrono::Duration::days(3))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    kobup_service::repositories::auth_tokens::create(pool, &user, token, "device", Some(&soon))
        .await
        .unwrap();
}

async fn get_status(client: &Client, url: String, token: Option<&str>) -> StatusCode {
    let mut req = client.get(url);
    if let Some(token) = token {
        req = req.bearer_auth(token);
    }
    req.send().await.unwrap().status()
}

#[tokio::test]
async fn private_projects_are_for_devices_ci_and_links() {
    let (client, base_url, token, pool, _root) = setup_with_pool().await;
    let mut projects = Vec::new();
    for slug in ["kobup", "hidden", "open"] {
        let project = create_project(&client, &base_url, &token, slug, slug).await;
        let id = project["id"].as_str().unwrap();
        let apk = create_test_apk(&format!("com.{slug}"), 1, "1.0");
        upload_published(&client, &base_url, &token, id, "stable", apk).await;
        projects.push(project);
    }
    let id = |i: usize| projects[i]["id"].as_str().unwrap();
    let set = async |project: &str, visibility: &str| {
        client
            .patch(format!("{base_url}/api/v1/admin/projects/{project}"))
            .bearer_auth(&token)
            .json(&json!({ "visibility": visibility }))
            .send()
            .await
            .unwrap()
            .status()
    };
    assert_eq!(set(id(1), "secret").await, StatusCode::BAD_REQUEST);
    assert_eq!(set(id(0), "private").await, StatusCode::BAD_REQUEST);
    assert_eq!(set(id(1), "private").await, StatusCode::OK);

    device_token(&pool, "phone").await;
    let own_ci = ci_token_for(&client, &base_url, &token, id(1)).await;
    let other_ci = ci_token_for(&client, &base_url, &token, id(2)).await;
    let body = json!({"name": "x", "channel": "stable"});
    let link = share(&client, &base_url, &token, &projects[1], body.clone()).await;
    let joined: Value = join(&client, &base_url, &link, None)
        .await
        .json()
        .await
        .unwrap();
    let guest = joined["token"].as_str().unwrap();
    let link = share(&client, &base_url, &token, &projects[2], body).await;
    let joined: Value = join(&client, &base_url, &link, None)
        .await
        .json()
        .await
        .unwrap();
    let other_guest = joined["token"].as_str().unwrap();

    for (who, auth, sees) in [
        ("nobody", None, false),
        ("paired device", Some("phone"), true),
        ("its CI", Some(own_ci.as_str()), true),
        ("another project's CI", Some(other_ci.as_str()), false),
        ("its guest", Some(guest), true),
        ("another app's guest", Some(other_guest), false),
    ] {
        let mut req = client.get(format!("{base_url}/api/v1/catalog"));
        if let Some(auth) = auth {
            req = req.bearer_auth(auth);
        }
        let items: Value = req.send().await.unwrap().json().await.unwrap();
        let listed = items
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["slug"] == "hidden");
        assert_eq!(listed, sees, "catalog for {who}");
        let expected = if sees {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        for path in ["projects/hidden/latest", "packages/com.hidden/latest"] {
            let status = get_status(&client, format!("{base_url}/api/v1/{path}"), auth).await;
            assert_eq!(status, expected, "{path} for {who}");
        }
    }
}

#[tokio::test]
async fn removing_a_device_signs_it_out() {
    let (client, base_url, token, pool, _root) = setup_with_pool().await;
    let project = create_project(&client, &base_url, &token, "app", "App").await;
    let link = share(
        &client,
        &base_url,
        &token,
        &project,
        json!({"name": "Sam", "channel": "stable"}),
    )
    .await;
    let joined: Value = join(&client, &base_url, &link, None)
        .await
        .json()
        .await
        .unwrap();
    let guest = joined["token"].as_str().unwrap();
    for name in ["phone", "tv", "old"] {
        device_token(&pool, name).await;
    }

    let register = async |name: &str, auth: Option<&str>| {
        let mut req = client
            .post(format!("{base_url}/api/v1/devices/register"))
            .json(&json!({ "deviceName": name }));
        if let Some(auth) = auth {
            req = req.bearer_auth(auth);
        }
        req.send().await.unwrap()
    };
    let mut ids = std::collections::HashMap::new();
    // "old" stands for a device registered before sign-ins were recorded.
    for (name, auth) in [
        ("phone", Some("phone")),
        ("tv", Some("tv")),
        ("sam", Some(guest)),
        ("old", None),
    ] {
        let body: Value = register(name, auth).await.json().await.unwrap();
        ids.insert(name, body["deviceId"].as_str().unwrap().to_string());
    }
    let heartbeat = async |device: &str, auth: &str| {
        client
            .post(format!("{base_url}/api/v1/devices/{device}/heartbeat"))
            .bearer_auth(auth)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status()
    };
    let devices = async || -> Vec<Value> {
        client
            .get(format!("{base_url}/api/v1/admin/devices"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    };
    let find = |list: &[Value], name: &str| list.iter().find(|d| d["deviceName"] == name).cloned();

    let list = devices().await;
    assert_eq!(
        find(&list, "phone").unwrap()["userEmail"],
        "admin@test.local"
    );
    assert_eq!(find(&list, "sam").unwrap()["guest"], true);
    assert_eq!(find(&list, "sam").unwrap()["sharedAs"], "Sam");
    assert!(find(&list, "old").unwrap()["userEmail"].is_null());

    let days_left = async || -> i64 {
        sqlx::query_scalar(
            "SELECT CAST(julianday(expires_at) - julianday('now') AS INTEGER) FROM auth_tokens WHERE token_hash = ?",
        )
        .bind(hex::encode(sha2::Sha256::digest("old")))
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert!(days_left().await < 4);
    assert_eq!(heartbeat(&ids["old"], "old").await, StatusCode::NO_CONTENT);
    assert!(days_left().await > 360, "checking in renews the sign-in");
    // Knowing a device's id must not let another sign-in take its place.
    assert_eq!(heartbeat(&ids["old"], guest).await, StatusCode::NO_CONTENT);
    let old = find(&devices().await, "old").unwrap();
    assert_eq!(old["userEmail"], "admin@test.local");
    assert_eq!(old["guest"], false);

    let catalog = format!("{base_url}/api/v1/catalog");
    for (name, auth) in [("phone", "phone"), ("sam", guest), ("old", "old")] {
        assert_eq!(
            get_status(&client, catalog.clone(), Some(auth)).await,
            StatusCode::OK
        );
        let resp = client
            .delete(format!("{base_url}/api/v1/admin/devices/{}", ids[name]))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            get_status(&client, catalog.clone(), Some(auth)).await,
            StatusCode::UNAUTHORIZED,
            "{name}"
        );
        assert_eq!(heartbeat(&ids[name], auth).await, StatusCode::UNAUTHORIZED);
        assert_eq!(
            register(name, Some(auth)).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let left = devices().await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["deviceName"], "tv");
    assert_eq!(
        get_status(&client, catalog, Some("tv")).await,
        StatusCode::OK
    );

    let viewer = create_viewer(&client, &base_url, &token).await;
    let resp = client
        .delete(format!("{base_url}/api/v1/admin/devices/{}", ids["tv"]))
        .bearer_auth(&viewer)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------------------
// Passkeys
// ---------------------------------------------------------------------------

/// A software authenticator plus the parts of a discoverable credential it leaves out:
/// it cannot store credentials, so it is told which one to use and whose it is.
struct TestPasskey {
    device: SoftPasskey,
    credential_id: Value,
    user_handle: Value,
}

impl TestPasskey {
    fn register(challenge: &Value) -> (Self, Value) {
        let mut options = challenge["options"].clone();
        let selection = &mut options["publicKey"]["authenticatorSelection"];
        assert_eq!(selection["residentKey"], "required");
        selection["residentKey"] = "discouraged".into();
        selection["requireResidentKey"] = false.into();
        let user_handle = options["publicKey"]["user"]["id"].clone();
        let mut device = SoftPasskey::new(true);
        let credential = device
            .do_registration(origin(), serde_json::from_value(options).unwrap())
            .expect("register");
        let credential = serde_json::to_value(credential).unwrap();
        let passkey = Self {
            device,
            credential_id: credential["rawId"].clone(),
            user_handle,
        };
        (passkey, credential)
    }

    fn sign(&mut self, challenge: &Value) -> Value {
        let mut options = challenge["options"].clone();
        options["publicKey"]["allowCredentials"] =
            json!([{"type": "public-key", "id": self.credential_id}]);
        let credential = self
            .device
            .do_authentication(origin(), serde_json::from_value(options).unwrap())
            .expect("authenticate");
        let mut credential = serde_json::to_value(credential).unwrap();
        credential["response"]["userHandle"] = self.user_handle.clone();
        credential
    }
}

fn origin() -> url::Url {
    "http://localhost".parse().unwrap()
}

async fn post_json(client: &Client, url: String, token: &str, body: Value) -> reqwest::Response {
    client
        .post(url)
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn passkey_signs_in_until_it_is_removed() {
    let (client, base_url, token) = setup().await;
    let admin = format!("{base_url}/api/v1/admin");
    let post = async |path: &str, body: Value| {
        post_json(&client, format!("{admin}/{path}"), &token, body).await
    };

    let challenge: Value = post("passkeys/register/start", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let (mut passkey, credential) = TestPasskey::register(&challenge);
    let finish = json!({
        "challengeId": challenge["challengeId"],
        "name": "Laptop",
        "credential": credential,
    });
    let resp = post("passkeys/register/finish", finish.clone()).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let resp = post("passkeys/register/finish", finish).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "challenge reuse");

    let start = async || -> Value {
        let resp = client
            .post(format!("{admin}/login/passkey/start"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        resp.json().await.unwrap()
    };
    let login = async |challenge: &Value, credential: &Value| {
        client
            .post(format!("{admin}/login/passkey/finish"))
            .json(&json!({"challengeId": challenge["challengeId"], "credential": credential}))
            .send()
            .await
            .unwrap()
    };

    let challenge = start().await;
    let credential = passkey.sign(&challenge);
    let resp = login(&challenge, &credential).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cookie = resp.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(cookie.starts_with("kobup_session="));
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["email"], "admin@test.local");
    assert_eq!(body["role"], "admin");
    let me = client
        .get(format!("{admin}/me"))
        .bearer_auth(body["token"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(me.status(), StatusCode::OK);

    let replay = login(&challenge, &credential).await;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
    let stale = login(&start().await, &credential).await;
    assert_eq!(stale.status(), StatusCode::UNAUTHORIZED);

    let list = async || -> Value {
        client
            .get(format!("{admin}/passkeys"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    };
    let listed = list().await;
    assert_eq!(listed[0]["name"], "Laptop");
    assert!(listed[0]["lastUsedAt"].is_string());

    let remove = async |auth: &str| {
        client
            .delete(format!(
                "{admin}/passkeys/{}",
                listed[0]["id"].as_str().unwrap()
            ))
            .bearer_auth(auth)
            .send()
            .await
            .unwrap()
            .status()
    };
    let viewer = create_viewer(&client, &base_url, &token).await;
    assert_eq!(remove(&viewer).await, StatusCode::NOT_FOUND);
    assert_eq!(remove(&token).await, StatusCode::NO_CONTENT);
    let challenge = start().await;
    let credential = passkey.sign(&challenge);
    let resp = login(&challenge, &credential).await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn passkey_registration_belongs_to_whoever_started_it() {
    let (client, base_url, token) = setup().await;
    let viewer = create_viewer(&client, &base_url, &token).await;
    let register = format!("{base_url}/api/v1/admin/passkeys/register");
    let challenge: Value = post_json(&client, format!("{register}/start"), &token, json!({}))
        .await
        .json()
        .await
        .unwrap();
    let (_, credential) = TestPasskey::register(&challenge);
    let finish = json!({
        "challengeId": challenge["challengeId"],
        "name": "Stolen",
        "credential": credential,
    });
    let resp = post_json(&client, format!("{register}/finish"), &viewer, finish).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn passkeys_are_off_without_a_domain_name() {
    let (client, base_url, _token, _pool, _root) =
        setup_with(|c| c.base_url = "http://192.0.2.1:8080".into()).await;
    let resp = client
        .post(format!("{base_url}/api/v1/admin/login/passkey/start"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}
