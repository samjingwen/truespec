use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use flate2::{Compression, write::GzEncoder};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tar::{Builder, Header};
use uuid::Uuid;

const CLI: &str = env!("CARGO_BIN_EXE_truespec");

struct Viewer {
    root: std::path::PathBuf,
    address: String,
    workspace: String,
    review: String,
}

impl Viewer {
    fn start(root: &Path, adapter: &str, source_path: &str) -> Self {
        let root = root.canonicalize().unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        write(
            &root,
            "truespec/config/project.json",
            &format!(
                "{{\n  \"version\": 1,\n  \"source\": {{\n    \"adapter\": \"{}\",\n    \"path\": \"{}\"\n  }}\n}}\n",
                adapter, source_path
            ),
        );
        let status: Value = serde_json::from_str(&command(&root, &["up", "--json"], true)).unwrap();
        let endpoint = string(&status["endpoint"]);
        let config: Value = serde_json::from_slice(
            &fs::read(service_home(&root).join("config/truespec/service.json")).unwrap(),
        )
        .unwrap();
        let response = reqwest::blocking::Client::new()
            .post(format!("{endpoint}__control/workspaces/register"))
            .bearer_auth(string(&config["token"]))
            .json(&json!({ "root": root }))
            .send()
            .unwrap();
        assert!(
            response.status().is_success(),
            "{}",
            response.text().unwrap()
        );
        let registration: Value = response.json().unwrap();
        let mut server = Self {
            root,
            address: endpoint
                .strip_prefix("http://")
                .unwrap()
                .trim_end_matches('/')
                .to_owned(),
            workspace: string(&registration["workspace_id"]).to_owned(),
            review: String::new(),
        };
        server.review = string(&server.get("/api/bootstrap")["review"]["id"]).to_owned();
        assert_eq!(server.http("GET", "/", &[], "").0, 200);
        server
    }

    fn http(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String, String) {
        let path = if let Some(suffix) = path.strip_prefix("/api/") {
            format!("/api/workspaces/{}/{}", self.workspace, suffix)
        } else {
            path.to_owned()
        };
        let mut client = TcpStream::connect(&self.address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(client, "{method} {path} HTTP/1.0\r\nConnection: close\r\n").unwrap();
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("host"))
        {
            write!(client, "Host: {}\r\n", self.address).unwrap();
        }
        for (name, value) in headers {
            write!(client, "{name}: {value}\r\n").unwrap();
        }
        write!(client, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        let code = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
        (code, headers.to_owned(), body.to_owned())
    }

    fn get(&self, path: &str) -> Value {
        let (code, _, body) = self.http("GET", path, &[], "");
        assert_eq!(code, 200, "{path}: {body}");
        serde_json::from_str(&body).unwrap()
    }

    fn post(&self, path: &str, expected: u16, data: Value) -> Value {
        let origin = format!("http://{}", self.address);
        let (code, _, body) = self.http(
            "POST",
            path,
            &[("Origin", &origin), ("Content-Type", "application/json")],
            &data.to_string(),
        );
        assert_eq!(code, expected, "{path}: {body}");
        if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&body).unwrap()
        }
    }

    fn board(&self) -> Value {
        self.get(&self.api(""))
    }

    fn api(&self, suffix: &str) -> String {
        format!("/api/reviews/{}{suffix}", self.review)
    }

    fn add(&self, id: &str, line: u64, body: &str) -> String {
        let page = self.get(&format!("/api/documents/{id}"));
        let item = self.post(
            &self.api("/comments"),
            201,
            json!({
                "document_id": id,
                "revision": page["revision"],
                "body": body,
                "target": { "kind": "line", "line": line },
            }),
        );
        string(&item["id"]).to_owned()
    }

    fn stop(&mut self) {
        command(&self.root, &["down", "--json"], true);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = configured_command(&self.root, &["down", "--json"]).output();
    }
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn doc_id<'a>(docs: &'a Value, path: &str) -> &'a str {
    string(
        &docs
            .as_array()
            .unwrap()
            .iter()
            .find(|doc| doc["path"] == path)
            .unwrap()["id"],
    )
}

fn command(root: &Path, args: &[&str], success: bool) -> String {
    let output = configured_command(root, args).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.success(), success, "{args:?}: {stderr}");
    String::from_utf8(output.stdout).unwrap()
}

fn service_home(root: &Path) -> std::path::PathBuf {
    root.canonicalize().unwrap().join(".test-service")
}

fn configured_command(root: &Path, args: &[&str]) -> Command {
    configured_binary_command(Path::new(CLI), root, args)
}

fn configured_binary_command(binary: &Path, root: &Path, args: &[&str]) -> Command {
    let root = root.canonicalize().unwrap();
    let home = service_home(&root);
    let mut command = Command::new(binary);
    command
        .current_dir(root)
        .env("PATH", "")
        .env("HOME", home.join("home"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("TRUESPEC_SERVICE_PORT", "0")
        .args(args);
    command
}

fn update_release_server(tag: &str, requests: usize) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let tag = tag.to_owned();
    let handle = thread::spawn(move || {
        for stream in listener.incoming().take(requests) {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = [0_u8; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            assert!(request.starts_with("GET /latest "));
            let body = json!({
                "tag_name": tag,
                "draft": false,
                "prerelease": false,
                "html_url": format!(
                    "https://github.com/samjingwen/truespec/releases/tag/{}",
                    tag
                ),
            })
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        }
    });
    (base, handle)
}

fn raw_update_server(body: Vec<u8>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0_u8; 4096];
        let _ = stream.read(&mut request).unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.write_all(&body).unwrap();
    });
    (base, handle)
}

fn release_target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        other => panic!("unsupported test host: {other:?}"),
    }
}

fn copied_binary(root: &Path, from: &str, to: &str) -> std::path::PathBuf {
    assert_eq!(from.len(), to.len());
    let path = root.join("bin/truespec");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut bytes = fs::read(CLI).unwrap();
    let mut replacements = 0;
    for offset in 0..=bytes.len() - from.len() {
        if &bytes[offset..offset + from.len()] == from.as_bytes() {
            bytes[offset..offset + to.len()].copy_from_slice(to.as_bytes());
            replacements += 1;
        }
    }
    assert!(replacements > 0);
    fs::write(&path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(target_os = "macos")]
    {
        let signed = Command::new("codesign")
            .args(["--force", "--sign", "-", path.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(
            signed.status.success(),
            "{}",
            String::from_utf8_lossy(&signed.stderr)
        );
    }
    let output = Command::new(&path).arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        format!("truespec {to}")
    );
    path
}

fn release_archive(binary: &Path, target: &str) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut archive = Builder::new(encoder);
    let bytes = fs::read(binary).unwrap();
    let mut header = Header::new_gnu();
    header.set_mode(0o755);
    header.set_size(bytes.len() as u64);
    header.set_cksum();
    archive
        .append_data(
            &mut header,
            format!("truespec-{target}/truespec"),
            bytes.as_slice(),
        )
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap()
}

fn update_artifact_server(
    tag: &str,
    target: &str,
    archive: Vec<u8>,
) -> (String, thread::JoinHandle<Vec<String>>) {
    update_artifact_server_with_checksum(tag, target, archive, None)
}

fn update_artifact_server_with_checksum(
    tag: &str,
    target: &str,
    archive: Vec<u8>,
    checksum_override: Option<String>,
) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let tag = tag.to_owned();
    let archive_name = format!("truespec-{target}.tar.gz");
    let checksum = format!(
        "{}  {archive_name}\n",
        checksum_override.unwrap_or_else(|| format!("{:x}", Sha256::digest(&archive)))
    );
    let handle = thread::spawn(move || {
        let mut paths = Vec::new();
        for stream in listener.incoming().take(3) {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = [0_u8; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            let path = request
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .to_owned();
            paths.push(path.clone());
            let body = if path == "/latest" {
                json!({
                    "tag_name": tag,
                    "draft": false,
                    "prerelease": false,
                    "html_url": format!(
                        "https://github.com/samjingwen/truespec/releases/tag/{}",
                        tag
                    ),
                })
                .to_string()
                .into_bytes()
            } else if path.ends_with(".sha256") {
                checksum.as_bytes().to_vec()
            } else {
                assert!(path.ends_with(&archive_name));
                archive.clone()
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
        paths
    });
    (base, handle)
}

fn isolated_update_command(binary: &Path, root: &Path, base: &str) -> Command {
    let home = service_home(root);
    let mut command = Command::new(binary);
    command
        .current_dir(root)
        .env("PATH", "")
        .env("HOME", home.join("home"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("TRUESPEC_SERVICE_PORT", "0")
        .env("TRUESPEC_TEST_ALLOW_SELF_UPDATE", "1")
        .env("TRUESPEC_TEST_UPDATE_BASE_URL", base)
        .arg("update");
    command
}

fn update_markers(root: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let home = service_home(root);
    let markers = [
        root.join("truespec/config/project.json"),
        root.join("truespec/.state/review.sqlite3"),
        home.join("config/truespec/service.json"),
        home.join("config/opencode/plugins/truespec/index.ts"),
    ];
    markers
        .into_iter()
        .enumerate()
        .map(|(index, path)| {
            let contents = format!("preserve-{index}\n").into_bytes();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &contents).unwrap();
            (path, contents)
        })
        .collect()
}

fn assert_markers(markers: &[(std::path::PathBuf, Vec<u8>)]) {
    for (path, expected) in markers {
        assert_eq!(&fs::read(path).unwrap(), expected, "{}", path.display());
    }
}

#[cfg(unix)]
fn install_fake_tailnet(
    root: &Path,
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;

    let binary = root.join("tailscale");
    let state = root.join("tailscale-state.json");
    let log = root.join("tailscale-commands.log");
    fs::write(
        &binary,
        format!(
            r#"#!/bin/sh
set -eu
printf '%s\n' "$*" >> "{log}"
if [ "$1 $2" = "status --json" ]; then
  printf '%s' '{{"BackendState":"Running","Self":{{"Online":true,"DNSName":"device.example.ts.net."}}}}'
elif [ "$1 $2 $3" = "serve status --json" ]; then
  if [ -f "{state}" ]; then
    IFS= read -r value < "{state}" || true
    printf '%s' "$value"
  else
    printf '{{}}'
  fi
elif [ "$1 $2" = "serve --bg" ]; then
  port="${{4#--https=}}"
  target="$5"
  printf '{{"TCP":{{"%s":{{"HTTPS":true}}}},"Web":{{"device.example.ts.net:%s":{{"Handlers":{{"/":{{"Proxy":"%s"}}}}}}}}}}' "$port" "$port" "$target" > "{state}"
elif [ "$1" = "serve" ] && [ "$3" = "off" ]; then
  printf '{{}}' > "{state}"
else
  exit 9
fi
"#,
            log = log.display(),
            state = state.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    (binary, state, log)
}

fn available_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for_file(path: &Path) {
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while !path.is_file() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn attach(root: &Path, destination: &str) -> Value {
    serde_json::from_str(&command(
        root,
        &[
            "connector",
            "attach",
            "--kind",
            "test",
            "--destination",
            destination,
            "--label",
            "Test",
        ],
        true,
    ))
    .unwrap()
}

fn connector_poll(root: &Path, connection: &str, wait: &str) -> Value {
    serde_json::from_str(&command(
        root,
        &[
            "connector",
            "poll",
            "--connection",
            connection,
            "--wait",
            wait,
        ],
        true,
    ))
    .unwrap()
}

#[test]
fn openspec_cross_document_handoff_survives_restart() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let spec = "openspec/specs/login/spec.md";
    let proposal = "openspec/changes/tweak/proposal.md";
    write(
        root,
        spec,
        "# Login\n\n## Timeout\n\nA clear statement.\n\n[Proposal](../../changes/tweak/proposal.md#scope)\n",
    );
    write(
        root,
        proposal,
        "# Update login\n\n## Scope\n\nA clear scope.\n",
    );
    write(
        root,
        "openspec/changes/tweak/specs/login/spec.md",
        "## ADDED Requirements\n\nDraft",
    );
    write(
        root,
        "openspec/changes/tweak/sketch.md",
        "Markdown outside the default schema",
    );
    write(root, "openspec/changes/archive/older/tasks.md", "# Tasks");
    let mut first = Viewer::start(root, "openspec", "openspec");
    let binding = attach(root, "cross-document-chat");
    let connection = string(&binding["connection_id"]).to_owned();
    let docs = first.get("/api/documents");
    assert_eq!(docs.as_array().unwrap().len(), 5);
    assert!(
        docs.as_array()
            .unwrap()
            .iter()
            .any(|doc| doc["kind"] == "delta")
    );
    assert!(
        docs.as_array()
            .unwrap()
            .iter()
            .any(|doc| doc["kind"] == "archived")
    );
    let one = doc_id(&docs, spec);
    let two = doc_id(&docs, proposal);
    let page = first.get(&format!("/api/documents/{one}"));
    assert!(string(&page["html"]).contains("#scope"));
    let one_comment = first.add(one, 5, "Check the boundary.");
    let two_comment = first.add(two, 5, "Clarify the scope.");
    first.stop();

    let mut second = Viewer::start(root, "markdown", "openspec");
    assert_eq!(second.review, first.review);
    let docs = second.get("/api/documents");
    assert_eq!(doc_id(&docs, spec), one);
    assert_eq!(doc_id(&docs, proposal), two);
    assert_eq!(second.board()["comments"].as_array().unwrap().len(), 2);
    let drafts = json!([{ "id": one_comment, "version": 1 }, { "id": two_comment, "version": 1 }]);
    let wrong = json!({ "key": Uuid::new_v4(), "end": true, "drafts": [
        { "id": one_comment, "version": 1 }, { "id": two_comment, "version": 100 }
    ] });
    second.post(&second.api("/submit"), 409, wrong);
    assert_eq!(second.board()["review"]["ended"], false);
    let send = json!({ "key": Uuid::new_v4(), "end": true, "drafts": drafts });
    let sent = second.post(&second.api("/submit"), 200, send.clone());
    assert_eq!(sent["count"], 2);
    assert_eq!(second.post(&second.api("/submit"), 200, send), sent);
    assert_eq!(second.board()["comments"][0]["delivery"], "queued");
    assert_eq!(second.board()["review"]["ended"], true);
    second.post(
        &second.api(&format!("/comments/{one_comment}")),
        409,
        json!({ "action": "resolve", "resolved": true }),
    );
    second.stop();

    write(root, spec, "Edited after submission.\n");
    fs::rename(
        root.join(proposal),
        root.join("openspec/changes/tweak/renamed.md"),
    )
    .unwrap();
    let envelope = connector_poll(root, &connection, "0");
    assert_eq!(envelope["event"], "batch");
    assert_eq!(envelope["session_ended"], true);
    let batch = string(&envelope["batch_id"]);
    let lease = string(&envelope["lease"]);
    assert_eq!(envelope["items"][0]["comment_id"], one_comment);
    assert_eq!(envelope["items"][0]["source"]["revision"], page["revision"]);
    assert_eq!(envelope["items"][0]["source"]["line"], 5);
    assert_eq!(envelope["items"][1]["comment_id"], two_comment);
    assert_eq!(envelope["items"][1]["source"]["path"], proposal);
    assert_eq!(envelope["items"][1]["body"], "Clarify the scope.");
    command(
        root,
        &[
            "connector",
            "delivered",
            batch,
            "--connection",
            &connection,
            "--lease",
            lease,
            "--receipt",
            "cross-document-message",
        ],
        true,
    );
    write(root, "cross-document-reply.md", "Handled both comments.\n");
    command(
        root,
        &[
            "connector",
            "respond",
            batch,
            "--connection",
            &connection,
            "--reply-id",
            "cross-document-reply",
            "--body-file",
            "cross-document-reply.md",
        ],
        true,
    );
    assert_eq!(connector_poll(root, &connection, "0")["event"], "ended");
    let mut final_viewer = Viewer::start(root, "markdown", "openspec");
    let history = final_viewer.board();
    assert_eq!(history["comments"][0]["delivery"], "replied");
    assert_eq!(history["comments"][0]["resolved"], false);
    assert_eq!(history["comments"][1]["path"], proposal);
    assert_eq!(history["comments"][1]["anchor"]["path"], proposal);
    assert_eq!(history["comments"][1]["location"]["status"], "missing");
    final_viewer.stop();
}

#[test]
fn markdown_refresh_and_stale_confirmation_keep_the_original_context() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let source = "docs/spec.md";
    write(
        root,
        source,
        "# Spec\n\nA stable statement.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n<script>throw 1</script>\n",
    );
    write(root, "elsewhere.md", "# Not part of this source");
    let mut viewer = Viewer::start(root, "markdown", "docs");
    let binding = attach(root, "stale-context-chat");
    let connection = string(&binding["connection_id"]).to_owned();
    let docs = viewer.get("/api/documents");
    assert_eq!(docs.as_array().unwrap().len(), 1);
    let id = doc_id(&docs, source);
    let path = format!("/api/documents/{id}");
    let (code, headers, body) = viewer.http("GET", &path, &[], "");
    assert_eq!(code, 200);
    assert!(!body.contains("<script>"));
    assert!(body.contains("<table>"));
    let etag = headers
        .lines()
        .find_map(|line| line.strip_prefix("etag: "))
        .unwrap();
    assert_eq!(
        viewer.http("GET", &path, &[("If-None-Match", etag)], "").0,
        304
    );
    assert!(
        viewer
            .http("GET", "/app.js", &[], "")
            .2
            .contains("initialize")
    );
    assert_eq!(
        viewer.http("GET", "/", &[("Host", "other.invalid")], "").0,
        403
    );
    assert_eq!(
        viewer
            .http(
                "POST",
                &viewer.api("/end"),
                &[("Origin", "http://other.invalid")],
                ""
            )
            .0,
        403
    );

    viewer.post(
        &viewer.api("/comments"),
        422,
        json!({
            "document_id": id,
            "revision": viewer.get(&path)["revision"],
            "body": "This should not queue a section.",
            "target": { "kind": "section", "heading": null },
        }),
    );
    let id = viewer.add(id, 1, "Clarify the statement.");
    assert_eq!(
        viewer.board()["comments"][0]["body"],
        "Clarify the statement."
    );
    write(
        root,
        source,
        "# After rewrite\n\nNo matching section remains.",
    );
    assert_eq!(
        viewer.http("GET", &path, &[("If-None-Match", etag)], "").0,
        200
    );
    assert_eq!(
        viewer.board()["comments"][0]["location"]["status"],
        "needs_review"
    );
    let mut send =
        json!({ "key": Uuid::new_v4(), "end": false, "drafts": [{ "id": id, "version": 1 }] });
    let before = viewer.post(&viewer.api("/submit"), 409, send.clone());
    assert!(string(&before["confirmation"]).len() > 10);
    send["confirmation"] = before["confirmation"].clone();
    viewer.post(&viewer.api("/submit"), 200, send);
    viewer.stop();
    let envelope = connector_poll(root, &connection, "0");
    assert_eq!(envelope["items"][0]["original"]["heading"][0], "Spec");
    assert_eq!(envelope["items"][0]["original"]["original"]["line"], 1);
    assert_eq!(
        envelope["items"][0]["source"]["anchor_status"],
        "needs_review"
    );
}

#[test]
fn a_waiting_agent_exits_when_a_browser_review_ends_without_feedback() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    write(root, "guide.md", "# Guide");
    let mut viewer = Viewer::start(root, "markdown", ".");
    let binding = attach(root, "waiting-chat");
    let mut listener = configured_command(
        root,
        &[
            "connector",
            "poll",
            "--connection",
            string(&binding["connection_id"]),
            "--wait",
            "30",
        ],
    );
    let listener = listener.stdout(Stdio::piped()).spawn().unwrap();
    viewer.post(&viewer.api("/end"), 204, json!({ "keep_drafts": false }));
    let output = listener.wait_with_output().unwrap();
    assert!(output.status.success());
    let event: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["event"], "ended");
    assert_eq!(
        event["next_step"],
        "The browser review has ended. Stop listening and continue in the original agent chat."
    );
    viewer.stop();
}

#[test]
fn hidden_viewer_and_attach_use_initialized_source_configuration() {
    for (mode, path, source_path) in [
        ("openspec", "openspec/specs/guide/spec.md", "openspec"),
        ("markdown", "documentation/guide.md", "documentation"),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        write(root, path, "# Guide\n");
        let mut viewer = Viewer::start(root, mode, source_path);
        assert!(
            viewer
                .get("/api/documents")
                .as_array()
                .unwrap()
                .iter()
                .any(|document| {
                    document["path"] == path
                        && document["kind"]
                            == if mode == "openspec" {
                                "spec"
                            } else {
                                "markdown"
                            }
                })
        );
        let attached: Value = serde_json::from_str(&command(
            root,
            &[
                "connector",
                "--protocol",
                "3",
                "attach",
                "--kind",
                "test",
                "--destination",
                "chat",
                "--label",
                "Test",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(attached["review_id"], viewer.review);
        viewer.stop();
    }

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    fs::create_dir(root.join(".git")).unwrap();
    write(root, "guide.md", "# Guide\n");
    write(
        root,
        "truespec/config/project.json",
        "{\n  \"version\": 1,\n  \"source\": {\n    \"adapter\": \"markdown\",\n    \"path\": \".\"\n  }\n}\n",
    );
    command(
        root,
        &[
            "connector",
            "--protocol",
            "99",
            "attach",
            "--kind",
            "test",
            "--destination",
            "chat",
            "--label",
            "Test",
        ],
        false,
    );
    assert!(!root.join("truespec/.state/review.sqlite3").exists());
}

#[test]
fn public_help_exposes_only_initialization_update_and_service_lifecycle() {
    let help = Command::new(CLI).arg("--help").output().unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for public in ["init", "update", "up", "status", "down"] {
        assert!(help.contains(&format!("  {public}")));
    }
    for hidden in [
        "service",
        "connector",
        "update-handoff",
        "serve",
        "setup",
        "listen",
        "ack",
        "complete",
        "reply",
        "relink",
    ] {
        assert!(!help.contains(&format!("  {hidden}")));
        if !matches!(hidden, "service" | "connector") {
            assert!(
                !Command::new(CLI)
                    .arg(hidden)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
    }
    assert!(
        Command::new(CLI)
            .args(["connector", "--help"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let up = Command::new(CLI).args(["up", "--help"]).output().unwrap();
    assert!(up.status.success());
    let up = String::from_utf8(up.stdout).unwrap();
    assert!(up.contains("--tailnet"));
    assert!(up.contains("--tailnet-port"));
    let init = Command::new(CLI).args(["init", "--help"]).output().unwrap();
    assert!(init.status.success());
    assert!(String::from_utf8(init.stdout).unwrap().contains("--repo"));
    let update = Command::new(CLI)
        .args(["update", "--help"])
        .output()
        .unwrap();
    assert!(update.status.success());
    assert!(
        !String::from_utf8(update.stdout)
            .unwrap()
            .contains("--protocol")
    );
    assert!(
        !Command::new(CLI)
            .args(["update", "--unexpected"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        !Command::new(CLI)
            .args(["up", "--tailnet-port", "9443"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn hidden_update_handoff_preflights_and_activates_global_integrations() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let home = service_home(&root);
    let global = home.join("config/truespec/config.json");
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(
        &global,
        r#"{"version":1,"integrations":["opencode","opencode"]}"#,
    )
    .unwrap();
    let installed = root.join("bin/truespec");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::write(&installed, "fixture").unwrap();
    let plan = home.join(format!(
        "state/truespec/.update-plan-{}.json",
        Uuid::new_v4()
    ));
    let args = |phase: &'static str| {
        vec![
            "update-handoff".to_owned(),
            "--protocol".to_owned(),
            "1".to_owned(),
            "--installed-binary".to_owned(),
            installed.to_string_lossy().into_owned(),
            "--plan".to_owned(),
            plan.to_string_lossy().into_owned(),
            phase.to_owned(),
        ]
    };
    let run = |arguments: Vec<String>| {
        configured_command(
            &root,
            &arguments.iter().map(String::as_str).collect::<Vec<_>>(),
        )
        .output()
        .unwrap()
    };

    assert!(run(args("preflight")).status.success());
    assert!(plan.is_file());
    let plugin = home.join("config/opencode/plugins/truespec/index.ts");
    assert!(!plugin.exists());
    assert!(run(args("activate")).status.success());
    assert!(!plan.exists());
    assert!(
        fs::read_to_string(plugin)
            .unwrap()
            .contains(installed.to_str().unwrap())
    );
    assert!(
        home.join("config/opencode/skills/truespec-review/SKILL.md")
            .is_file()
    );
    assert!(!root.join("truespec").exists());
}

#[test]
fn hidden_update_handoff_handles_empty_selection_and_rejects_concurrent_edits() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let home = service_home(&root);
    let installed = root.join("bin/truespec");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::write(&installed, "fixture").unwrap();
    let invoke = |plan: &Path, phase: &str| {
        configured_command(
            &root,
            &[
                "update-handoff",
                "--protocol",
                "1",
                "--installed-binary",
                installed.to_str().unwrap(),
                "--plan",
                plan.to_str().unwrap(),
                phase,
            ],
        )
        .output()
        .unwrap()
    };

    let empty_plan = home.join(format!(
        "state/truespec/.update-plan-{}.json",
        Uuid::new_v4()
    ));
    assert!(invoke(&empty_plan, "preflight").status.success());
    assert!(invoke(&empty_plan, "activate").status.success());
    assert!(!home.join("config/opencode").exists());

    let global = home.join("config/truespec/config.json");
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(&global, r#"{"version":1,"integrations":["opencode"]}"#).unwrap();
    let plugin = home.join("config/opencode/plugins/truespec/index.ts");
    fs::create_dir_all(plugin.parent().unwrap()).unwrap();
    fs::write(&plugin, "user version").unwrap();
    let raced_plan = home.join(format!(
        "state/truespec/.update-plan-{}.json",
        Uuid::new_v4()
    ));
    assert!(invoke(&raced_plan, "preflight").status.success());
    fs::write(&plugin, "newer user version").unwrap();
    let raced = invoke(&raced_plan, "activate");
    assert!(!raced.status.success());
    assert_eq!(fs::read_to_string(plugin).unwrap(), "newer user version");
    assert!(!raced_plan.exists());
}

#[test]
fn update_repairs_integrations_when_current_and_never_downgrades() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let home = service_home(&root);
    let global = home.join("config/truespec/config.json");
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(&global, r#"{"version":1,"integrations":["opencode"]}"#).unwrap();
    let (current_base, current_server) = update_release_server("v0.1.1", 1);
    let current = configured_command(&root, &["update"])
        .env("TRUESPEC_TEST_ALLOW_SELF_UPDATE", "1")
        .env("TRUESPEC_TEST_UPDATE_BASE_URL", current_base)
        .output()
        .unwrap();
    assert!(
        current.status.success(),
        "{}",
        String::from_utf8_lossy(&current.stderr)
    );
    assert!(String::from_utf8_lossy(&current.stdout).contains("already current"));
    assert!(
        home.join("config/opencode/plugins/truespec/index.ts")
            .is_file()
    );
    current_server.join().unwrap();

    let executable_before = fs::read(CLI).unwrap();
    let (older_base, older_server) = update_release_server("v0.1.0", 1);
    let older = configured_command(&root, &["update"])
        .env("TRUESPEC_TEST_ALLOW_SELF_UPDATE", "1")
        .env("TRUESPEC_TEST_UPDATE_BASE_URL", older_base)
        .output()
        .unwrap();
    assert!(
        older.status.success(),
        "{}",
        String::from_utf8_lossy(&older.stderr)
    );
    assert!(String::from_utf8_lossy(&older.stdout).contains("no downgrade"));
    assert_eq!(fs::read(CLI).unwrap(), executable_before);
    older_server.join().unwrap();
}

#[test]
fn copied_binary_updates_itself_from_loopback_outside_a_repository() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let target = release_target();
    let archive = release_archive(&candidate, target);
    let (base, server) = update_artifact_server("v0.1.2", target, archive);
    let original = fs::read(CLI).unwrap();
    let candidate_before = fs::read(&candidate).unwrap();
    let home = service_home(&root);
    let output = Command::new(&installed)
        .current_dir(&root)
        .env("PATH", "")
        .env("HOME", home.join("home"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("TRUESPEC_SERVICE_PORT", "0")
        .env("TRUESPEC_TEST_ALLOW_SELF_UPDATE", "1")
        .env("TRUESPEC_TEST_UPDATE_BASE_URL", base)
        .arg("update")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Updated TrueSpec to 0.1.2"));
    let version = Command::new(&installed).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        "truespec 0.1.2"
    );
    assert_eq!(fs::read(&candidate).unwrap(), candidate_before);
    assert_eq!(fs::read(CLI).unwrap(), original);
    assert!(!root.join(".git").exists());
    assert!(!root.join("truespec").exists());
    let status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(status["state"], "stopped");
    let requests = server.join().unwrap();
    assert_eq!(
        requests,
        [
            "/latest",
            &format!("/releases/download/v0.1.2/truespec-{target}.tar.gz.sha256"),
            &format!("/releases/download/v0.1.2/truespec-{target}.tar.gz"),
        ]
    );
}

#[test]
fn update_resumes_the_same_local_review_and_connector_state() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    write(&root, "guide.md", "# Guide\n\nReview this text.\n");
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let attach_output = configured_binary_command(
        &installed,
        &root,
        &[
            "connector",
            "attach",
            "--kind",
            "test",
            "--destination",
            "update-chat",
            "--label",
            "Update test",
        ],
    )
    .output()
    .unwrap();
    assert!(
        attach_output.status.success(),
        "{}",
        String::from_utf8_lossy(&attach_output.stderr)
    );
    let binding: Value = serde_json::from_slice(&attach_output.stdout).unwrap();
    let workspace = string(&binding["workspace_id"]);
    let review = string(&binding["review_id"]);
    let connection = string(&binding["connection_id"]);
    let status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(status["state"], "running");
    assert_eq!(status["version"], "0.1.1");
    let endpoint = string(&status["endpoint"]);
    let origin = endpoint.trim_end_matches('/');
    let client = reqwest::blocking::Client::new();
    let general = |body: &str| {
        let response = client
            .post(format!(
                "{endpoint}api/workspaces/{workspace}/reviews/{review}/general"
            ))
            .header("Origin", origin)
            .json(&json!({ "body": body }))
            .send()
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CREATED);
    };
    general("Submitted before update");
    let board_url = format!("{endpoint}api/workspaces/{workspace}/reviews/{review}");
    let first_board: Value = client.get(&board_url).send().unwrap().json().unwrap();
    let first_comment = &first_board["comments"][0];
    let submitted = client
        .post(format!("{board_url}/submit"))
        .header("Origin", origin)
        .json(&json!({
            "key": Uuid::new_v4(),
            "drafts": [{
                "id": first_comment["id"],
                "version": first_comment["version"],
            }],
            "end": false,
            "confirmation": null,
        }))
        .send()
        .unwrap();
    assert_eq!(submitted.status(), reqwest::StatusCode::OK);
    general("Queued during update");
    let before: Value = client.get(&board_url).send().unwrap().json().unwrap();
    assert_eq!(before["comments"].as_array().unwrap().len(), 2);
    assert!(before["comments"][0]["batch_id"].is_string());
    assert!(before["comments"][1]["batch_id"].is_null());

    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let updated = isolated_update_command(&installed, &root, &base)
        .output()
        .unwrap();
    assert!(
        updated.status.success(),
        "{}",
        String::from_utf8_lossy(&updated.stderr)
    );
    server.join().unwrap();

    let new_status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(new_status["state"], "running");
    assert_eq!(new_status["version"], "0.1.2");
    let new_endpoint = string(&new_status["endpoint"]);
    let after: Value = client
        .get(format!(
            "{new_endpoint}api/workspaces/{workspace}/reviews/{review}"
        ))
        .send()
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(after["review"]["id"], before["review"]["id"]);
    assert_eq!(after["review"]["ended"], false);
    assert_eq!(after["comments"], before["comments"]);

    let reattached = configured_binary_command(
        &installed,
        &root,
        &[
            "connector",
            "attach",
            "--kind",
            "test",
            "--destination",
            "update-chat",
            "--label",
            "Update test",
        ],
    )
    .output()
    .unwrap();
    assert!(reattached.status.success());
    let reattached: Value = serde_json::from_slice(&reattached.stdout).unwrap();
    assert_eq!(string(&reattached["review_id"]), review);
    assert_eq!(string(&reattached["connection_id"]), connection);
    assert!(
        configured_binary_command(&installed, &root, &["down", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[cfg(unix)]
#[test]
fn update_preserves_verified_tailnet_listener_and_port() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let (tailscale, tailnet_state, tailnet_log) = install_fake_tailnet(&root);
    let service_port = available_port();
    let https_port = "18443";
    let started = configured_binary_command(
        &installed,
        &root,
        &["up", "--tailnet", "--tailnet-port", https_port, "--json"],
    )
    .env("TRUESPEC_SERVICE_PORT", service_port.to_string())
    .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let started: Value = serde_json::from_slice(&started.stdout).unwrap();
    assert_eq!(started["tailnet"]["enabled"], true);
    assert_eq!(started["tailnet"]["verified"], true);
    assert_eq!(started["tailnet"]["https_port"], 18_443);
    let state_before = fs::read(&tailnet_state).unwrap();

    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let updated = isolated_update_command(&installed, &root, &base)
        .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
        .output()
        .unwrap();
    assert!(
        updated.status.success(),
        "{}",
        String::from_utf8_lossy(&updated.stderr)
    );
    server.join().unwrap();
    assert_eq!(fs::read(&tailnet_state).unwrap(), state_before);
    let commands = fs::read_to_string(&tailnet_log).unwrap();
    assert!(!commands.contains("serve --https=18443 off"));

    let status = configured_binary_command(&installed, &root, &["status", "--json"])
        .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
        .output()
        .unwrap();
    assert!(status.status.success());
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["version"], "0.1.2");
    assert_eq!(status["tailnet"]["enabled"], true);
    assert_eq!(status["tailnet"]["verified"], true);
    assert_eq!(status["tailnet"]["https_port"], 18_443);

    assert!(
        configured_binary_command(&installed, &root, &["down", "--json"])
            .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn update_refuses_an_incompatible_service_without_signaling_or_mutation() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let running = configured_binary_command(&candidate, &root, &["up", "--json"])
        .output()
        .unwrap();
    assert!(
        running.status.success(),
        "{}",
        String::from_utf8_lossy(&running.stderr)
    );
    let running: Value = serde_json::from_slice(&running.stdout).unwrap();
    let pid = running["pid"].as_u64().unwrap();
    let installed_before = fs::read(&installed).unwrap();
    let project = root.join("truespec/config/project.json");
    let review = root.join("truespec/.state/review.sqlite3");
    let plugin = service_home(&root).join("config/opencode/plugins/truespec/index.ts");
    for (path, contents) in [
        (&project, "project marker"),
        (&review, "review marker"),
        (&plugin, "integration marker"),
    ] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let refused = isolated_update_command(&installed, &root, &base)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("incompatible"));
    assert_eq!(server.join().unwrap().len(), 3);
    assert_eq!(fs::read(&installed).unwrap(), installed_before);
    assert_eq!(fs::read_to_string(&project).unwrap(), "project marker");
    assert_eq!(fs::read_to_string(&review).unwrap(), "review marker");
    assert_eq!(fs::read_to_string(&plugin).unwrap(), "integration marker");
    let still_running: Value = serde_json::from_slice(
        &configured_binary_command(&candidate, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(still_running["state"], "running");
    assert_eq!(still_running["pid"], pid);
    assert!(
        configured_binary_command(&candidate, &root, &["down", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[cfg(unix)]
#[test]
fn update_refuses_unverified_tailnet_ownership_without_listener_mutation() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let (tailscale, tailnet_state, tailnet_log) = install_fake_tailnet(&root);
    let started = configured_binary_command(
        &installed,
        &root,
        &["up", "--tailnet", "--tailnet-port", "18443", "--json"],
    )
    .env("TRUESPEC_SERVICE_PORT", available_port().to_string())
    .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let started: Value = serde_json::from_slice(&started.stdout).unwrap();
    let pid = started["pid"].as_u64().unwrap();
    let occupied = json!({
        "TCP": {"18443": {"HTTPS": true}},
        "Web": {
            "device.example.ts.net:18443": {
                "Handlers": {"/": {"Proxy": "http://127.0.0.1:9/"}}
            }
        }
    })
    .to_string();
    fs::write(&tailnet_state, &occupied).unwrap();
    let installed_before = fs::read(&installed).unwrap();
    let plugin = service_home(&root).join("config/opencode/plugins/truespec/index.ts");
    fs::create_dir_all(plugin.parent().unwrap()).unwrap();
    fs::write(&plugin, "integration marker").unwrap();

    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let refused = isolated_update_command(&installed, &root, &base)
        .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("not verified"));
    assert_eq!(server.join().unwrap().len(), 3);
    assert_eq!(fs::read(&installed).unwrap(), installed_before);
    assert_eq!(fs::read_to_string(&plugin).unwrap(), "integration marker");
    assert_eq!(fs::read_to_string(&tailnet_state).unwrap(), occupied);
    let commands = fs::read_to_string(&tailnet_log).unwrap();
    assert!(!commands.contains("serve --https=18443 off"));
    let status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(status["state"], "running");
    assert_eq!(status["pid"], pid);

    let config: Value = serde_json::from_slice(
        &fs::read(service_home(&root).join("config/truespec/service.json")).unwrap(),
    )
    .unwrap();
    fs::write(
        &tailnet_state,
        json!({
            "TCP": {"18443": {"HTTPS": true}},
            "Web": {
                "device.example.ts.net:18443": {
                    "Handlers": {"/": {"Proxy": config["tailnet"]["target"]}}
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    assert!(
        configured_binary_command(&installed, &root, &["down", "--json"])
            .env("TRUESPEC_TAILSCALE_BIN", &tailscale)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn update_rolls_forward_after_integration_race_and_repairs_idempotently() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let home = service_home(&root);
    let global = home.join("config/truespec/config.json");
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(&global, r#"{"version":1,"integrations":["opencode"]}"#).unwrap();
    let plugin = home.join("config/opencode/plugins/truespec/index.ts");
    fs::create_dir_all(plugin.parent().unwrap()).unwrap();
    fs::write(&plugin, "preflight version").unwrap();
    let pause = root.join("pause-after-preflight");
    let started = pause.with_extension("started");
    fs::write(&pause, "pause").unwrap();
    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let mut command = isolated_update_command(&installed, &root, &base);
    command
        .env("TRUESPEC_TEST_UPDATE_PAUSE_AFTER_PREFLIGHT", &pause)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    wait_for_file(&started);
    fs::write(&plugin, "concurrent user edit").unwrap();
    fs::remove_file(&pause).unwrap();
    let failed = child.wait_with_output().unwrap();
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(&failed.stderr)
            .contains("binary update completed, but integration refresh did not")
    );
    assert_eq!(
        Command::new(&installed)
            .arg("--version")
            .output()
            .unwrap()
            .stdout,
        b"truespec 0.1.2\n"
    );
    assert_eq!(fs::read_to_string(&plugin).unwrap(), "concurrent user edit");
    server.join().unwrap();

    let (repair_base, repair_server) = update_release_server("v0.1.2", 1);
    let repaired = isolated_update_command(&installed, &root, &repair_base)
        .output()
        .unwrap();
    assert!(
        repaired.status.success(),
        "{}",
        String::from_utf8_lossy(&repaired.stderr)
    );
    assert!(String::from_utf8_lossy(&repaired.stdout).contains("already current"));
    assert_ne!(fs::read_to_string(&plugin).unwrap(), "concurrent user edit");
    repair_server.join().unwrap();
}

#[test]
fn concurrent_updates_serialize_and_recheck_the_installed_version() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    assert!(
        configured_binary_command(&installed, &root, &["up", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let target = release_target();
    let pause = root.join("pause-after-preflight");
    let started = pause.with_extension("started");
    fs::write(&pause, "pause").unwrap();
    let (first_base, first_server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let mut first_command = isolated_update_command(&installed, &root, &first_base);
    first_command
        .env("TRUESPEC_TEST_UPDATE_PAUSE_AFTER_PREFLIGHT", &pause)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let first = first_command.spawn().unwrap();
    wait_for_file(&started);

    let (second_base, second_server) = update_release_server("v0.1.2", 1);
    let second = isolated_update_command(&installed, &root, &second_base)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    fs::remove_file(&pause).unwrap();
    let first = first.wait_with_output().unwrap();
    let second = second.wait_with_output().unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(String::from_utf8_lossy(&second.stdout).contains("already current"));
    assert_eq!(first_server.join().unwrap().len(), 3);
    second_server.join().unwrap();
    assert_eq!(
        Command::new(&installed)
            .arg("--version")
            .output()
            .unwrap()
            .stdout,
        b"truespec 0.1.2\n"
    );
    let status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(status["state"], "running");
    assert_eq!(status["version"], "0.1.2");
    assert!(
        configured_binary_command(&installed, &root, &["down", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn update_reports_local_restart_failure_and_remains_recoverable() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let candidate = copied_binary(&root.join("candidate"), "0.1.1", "0.1.2");
    let started = configured_binary_command(&installed, &root, &["up", "--json"])
        .output()
        .unwrap();
    assert!(started.status.success());
    let target = release_target();
    let (base, server) =
        update_artifact_server("v0.1.2", target, release_archive(&candidate, target));
    let failed = isolated_update_command(&installed, &root, &base)
        .env("TRUESPEC_TEST_FAIL_SERVICE_RESTART", "1")
        .output()
        .unwrap();
    assert!(!failed.status.success());
    let error = String::from_utf8_lossy(&failed.stderr);
    assert!(error.contains("binary and integrations updated to 0.1.2"));
    assert!(error.contains("Run `truespec up`"));
    server.join().unwrap();

    let status: Value = serde_json::from_slice(
        &configured_binary_command(&installed, &root, &["status", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(status["state"], "stopped");
    let recovered = configured_binary_command(&installed, &root, &["up", "--json"])
        .output()
        .unwrap();
    assert!(recovered.status.success());
    let recovered: Value = serde_json::from_slice(&recovered.stdout).unwrap();
    assert_eq!(recovered["version"], "0.1.2");
    assert!(
        configured_binary_command(&installed, &root, &["down", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn update_rejects_debug_builds_and_malformed_release_metadata_without_mutation() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
    let installed_before = fs::read(&installed).unwrap();
    let markers = update_markers(&root);
    let home = service_home(&root);
    let debug = Command::new(&installed)
        .current_dir(&root)
        .env("PATH", "")
        .env("HOME", home.join("home"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_HOME", home.join("data"))
        .arg("update")
        .output()
        .unwrap();
    assert!(!debug.status.success());
    assert!(String::from_utf8_lossy(&debug.stderr).contains("Debug TrueSpec builds"));
    assert_eq!(fs::read(&installed).unwrap(), installed_before);
    assert_markers(&markers);

    let (base, server) = raw_update_server(b"not release json".to_vec());
    let malformed = isolated_update_command(&installed, &root, &base)
        .output()
        .unwrap();
    assert!(!malformed.status.success());
    assert!(String::from_utf8_lossy(&malformed.stderr).contains("release metadata"));
    assert_eq!(fs::read(&installed).unwrap(), installed_before);
    assert_markers(&markers);
    server.join().unwrap();
}

#[test]
fn update_rejects_checksum_archive_and_version_failures_without_mutation() {
    let candidate_fixture = tempfile::tempdir().unwrap();
    let candidate_root = candidate_fixture.path().canonicalize().unwrap();
    let candidate = copied_binary(&candidate_root, "0.1.1", "0.1.2");
    let target = release_target();
    let valid_archive = release_archive(&candidate, target);

    for (name, tag, archive, checksum) in [
        (
            "checksum",
            "v0.1.2",
            valid_archive.clone(),
            Some("0".repeat(64)),
        ),
        ("archive", "v0.1.2", b"not a gzip archive".to_vec(), None),
        ("version", "v0.1.3", valid_archive.clone(), None),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let installed = copied_binary(&root.join("installed"), "0.1.1", "0.1.1");
        let installed_before = fs::read(&installed).unwrap();
        let markers = update_markers(&root);
        let (base, server) = update_artifact_server_with_checksum(tag, target, archive, checksum);
        let output = isolated_update_command(&installed, &root, &base)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert_eq!(fs::read(&installed).unwrap(), installed_before, "{name}");
        assert_markers(&markers);
        assert_eq!(server.join().unwrap().len(), 3);
    }
}

#[cfg(unix)]
#[test]
fn update_rejects_unwritable_installations_and_unsupported_hosts_without_mutation() {
    use std::os::unix::fs::PermissionsExt;

    let unwritable_fixture = tempfile::tempdir().unwrap();
    let unwritable_root = unwritable_fixture.path().canonicalize().unwrap();
    let installed = copied_binary(&unwritable_root.join("installed"), "0.1.1", "0.1.1");
    let installed_before = fs::read(&installed).unwrap();
    let markers = update_markers(&unwritable_root);
    let parent = installed.parent().unwrap();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o555)).unwrap();
    let unwritable = isolated_update_command(&installed, &unwritable_root, "http://127.0.0.1:9/")
        .output()
        .unwrap();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!unwritable.status.success());
    assert_eq!(fs::read(&installed).unwrap(), installed_before);
    assert_markers(&markers);

    let unsupported_fixture = tempfile::tempdir().unwrap();
    let unsupported_root = unsupported_fixture.path().canonicalize().unwrap();
    let unsupported_binary = copied_binary(&unsupported_root.join("installed"), "0.1.1", "0.1.1");
    let unsupported_before = fs::read(&unsupported_binary).unwrap();
    let unsupported_markers = update_markers(&unsupported_root);
    let (base, server) = update_release_server("v0.1.2", 1);
    let unsupported = isolated_update_command(&unsupported_binary, &unsupported_root, &base)
        .env("TRUESPEC_TEST_UPDATE_OS", "windows")
        .output()
        .unwrap();
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("unsupported update platform"));
    assert_eq!(fs::read(&unsupported_binary).unwrap(), unsupported_before);
    assert_markers(&unsupported_markers);
    server.join().unwrap();
}

#[test]
fn init_detects_sources_requires_the_root_and_preserves_state() {
    let fixture = tempfile::tempdir().unwrap();
    let fixture_root = fixture.path().canonicalize().unwrap();
    let root = fixture_root.as_path();
    fs::create_dir(root.join(".git")).unwrap();
    write(root, "openspec/specs/guide/spec.md", "# Guide\n");
    write(root, "truespec/.state/keep", "preserve");
    let config_home = root.join("user-config");
    let service_state = root.join("user-state");
    let service_data = root.join("user-data");
    let service_home = root.join("user-home");
    let run = |cwd: &Path, args: &[&str]| {
        Command::new(CLI)
            .current_dir(cwd)
            .env("HOME", &service_home)
            .env("XDG_CONFIG_HOME", &config_home)
            .env("XDG_STATE_HOME", &service_state)
            .env("XDG_DATA_HOME", &service_data)
            .env("TRUESPEC_SERVICE_PORT", "0")
            .args(args)
            .output()
            .unwrap()
    };

    let missing = run(root, &["init"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--integration opencode"));
    assert!(!root.join("truespec/config/project.json").exists());
    let unknown = run(root, &["init", "--integration", "missing"]);
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("Unknown coding integration"));
    assert!(!root.join("truespec/config/project.json").exists());

    let first = run(
        root,
        &[
            "init",
            "--integration",
            "opencode",
            "--integration",
            "opencode",
        ],
    );
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(!root.join("truespec/config/project.json").exists());
    let global = fs::read_to_string(config_home.join("truespec/config.json")).unwrap();
    assert!(global.contains(r#""integrations": ["#));
    assert_eq!(global.matches("\"opencode\"").count(), 1);
    assert!(!global.contains("\"source\""));
    let exclude = fs::read_to_string(root.join(".git/info/exclude")).unwrap();
    assert!(exclude.contains("/truespec/.state/"));
    assert_eq!(exclude.matches("/truespec/.state/").count(), 1);
    assert_eq!(
        fs::read_to_string(root.join("truespec/.state/keep")).unwrap(),
        "preserve"
    );
    assert!(run(root, &["init"]).status.success());
    assert_eq!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .matches("/truespec/.state/")
            .count(),
        1
    );

    fs::create_dir(root.join("nested")).unwrap();
    let nested = run(&root.join("nested"), &["init", "--integration", "opencode"]);
    assert!(!nested.status.success());
    assert!(String::from_utf8_lossy(&nested.stderr).contains("repository root"));

    let markdown = tempfile::tempdir().unwrap();
    let markdown_root = markdown.path();
    fs::create_dir(markdown_root.join(".git")).unwrap();
    write(markdown_root, "documentation/readme.md", "# Read me\n");
    let explicit = run(
        markdown_root,
        &[
            "init",
            "--source",
            "markdown",
            "--source-path",
            "documentation",
            "--all",
        ],
    );
    assert!(
        explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
    assert!(!markdown_root.join("truespec/config/project.json").exists());
    let global = fs::read_to_string(config_home.join("truespec/config.json")).unwrap();
    assert!(global.contains(r#""adapter": "markdown""#));
    assert!(global.contains(r#""path": "documentation""#));

    let repository_override = run(
        markdown_root,
        &[
            "init",
            "--repo",
            "--source",
            "markdown",
            "--source-path",
            "documentation",
        ],
    );
    assert!(
        repository_override.status.success(),
        "{}",
        String::from_utf8_lossy(&repository_override.stderr)
    );
    let config = fs::read_to_string(markdown_root.join("truespec/config/project.json")).unwrap();
    assert!(config.contains(r#""adapter": "markdown""#));
    assert!(config.contains(r#""path": "documentation""#));
    assert!(run(root, &["down", "--json"]).status.success());
}

#[test]
fn explicit_attach_lazily_initializes_but_other_connector_operations_do_not() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repository");
    fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, "guide.md", "# Guide\n");

    let stale = configured_command(
        &root,
        &[
            "connector",
            "--protocol",
            "2",
            "attach",
            "--kind",
            "test",
            "--destination",
            "stale",
            "--label",
            "Test",
        ],
    )
    .output()
    .unwrap();
    assert!(!stale.status.success());
    assert!(!root.join("truespec/.state").exists());
    assert!(!root.join(".git/info/exclude").exists());

    command(
        &root,
        &[
            "connector",
            "poll",
            "--connection",
            "missing",
            "--wait",
            "0",
        ],
        false,
    );
    assert!(!root.join("truespec/.state").exists());
    assert!(!root.join(".git/info/exclude").exists());

    let first = attach(&root, "chat");
    assert!(root.join("truespec/.state/review.sqlite3").is_file());
    assert!(!root.join("truespec/config/project.json").exists());
    assert_eq!(attach(&root, "chat"), first);
    assert!(
        fs::read_to_string(root.join(".git/info/exclude"))
            .unwrap()
            .contains("/truespec/.state/")
    );
    command(&root, &["down", "--json"], true);
}

#[test]
fn explicit_attach_lazily_initializes_a_linked_worktree() {
    let fixture = tempfile::tempdir().unwrap();
    let linked = fixture.path().join("linked");
    let common = fixture.path().join("common/.git");
    let gitdir = common.join("worktrees/linked");
    fs::create_dir_all(&linked).unwrap();
    fs::create_dir_all(&gitdir).unwrap();
    fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .unwrap();
    fs::write(gitdir.join("commondir"), "../..").unwrap();
    write(&linked, "guide.md", "# Linked\n");

    let binding = attach(&linked, "linked-chat");
    assert!(binding["workspace_id"].as_str().is_some());
    assert!(linked.join("truespec/.state/review.sqlite3").is_file());
    assert!(
        fs::read_to_string(common.join("info/exclude"))
            .unwrap()
            .contains("/truespec/.state/")
    );
    command(&linked, &["down", "--json"], true);
}

#[test]
fn explicit_attach_refuses_unsupported_state_before_git_changes() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repository");
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(root.join("truespec/.state")).unwrap();
    write(&root, "guide.md", "# Guide\n");
    let connection = Connection::open(root.join("truespec/.state/review.sqlite3")).unwrap();
    connection.pragma_update(None, "user_version", 999).unwrap();
    drop(connection);

    let output = configured_command(
        &root,
        &[
            "connector",
            "attach",
            "--kind",
            "test",
            "--destination",
            "chat",
            "--label",
            "Test",
        ],
    )
    .output()
    .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported"));
    assert!(!root.join(".git/info/exclude").exists());
    let connection = Connection::open(root.join("truespec/.state/review.sqlite3")).unwrap();
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        999
    );
}

#[test]
fn init_excludes_state_for_a_linked_worktree() {
    let fixture = tempfile::tempdir().unwrap();
    let fixture_root = fixture.path().canonicalize().unwrap();
    let common = fixture_root.join("common/.git");
    let root = fixture_root.join("linked");
    let gitdir = common.join("worktrees/linked");
    fs::create_dir_all(&gitdir).unwrap();
    fs::create_dir_all(&root).unwrap();
    write(&root, "guide.md", "# Guide\n");
    fs::write(root.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
    fs::write(gitdir.join("commondir"), "../..\n").unwrap();

    let config = fixture_root.join("config");
    let state = fixture_root.join("state");
    let data = fixture_root.join("data");
    let home = fixture_root.join("home");
    let initialized = Command::new(CLI)
        .current_dir(&root)
        .args(["init", "--integration", "opencode"])
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", &state)
        .env("XDG_DATA_HOME", &data)
        .env("TRUESPEC_SERVICE_PORT", "0")
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        initialized.status.success(),
        "{}",
        String::from_utf8_lossy(&initialized.stderr)
    );
    let exclude = fs::read_to_string(common.join("info/exclude")).unwrap();
    assert_eq!(exclude.matches("/truespec/.state/").count(), 1);
    assert!(!root.join("truespec/config/project.json").exists());

    assert!(
        Command::new(CLI)
            .args(["down", "--json"])
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", &state)
            .env("XDG_DATA_HOME", &data)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn init_keeps_real_git_status_clean() {
    let fixture = tempfile::tempdir().unwrap();
    let fixture_root = fixture.path().canonicalize().unwrap();
    let root = fixture_root.join("repository");
    fs::create_dir(&root).unwrap();
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["init", "--quiet"])
            .status()
            .unwrap()
            .success()
    );
    write(&root, "guide.md", "# Guide\n");
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["add", "guide.md"])
            .status()
            .unwrap()
            .success()
    );
    let before = Command::new("git")
        .current_dir(&root)
        .args(["status", "--porcelain"])
        .output()
        .unwrap()
        .stdout;

    let config = fixture_root.join("config");
    let state = fixture_root.join("state");
    let data = fixture_root.join("data");
    let home = fixture_root.join("home");
    let initialized = Command::new(CLI)
        .current_dir(&root)
        .args(["init", "--integration", "opencode"])
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", &state)
        .env("XDG_DATA_HOME", &data)
        .env("TRUESPEC_SERVICE_PORT", "0")
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        initialized.status.success(),
        "{}",
        String::from_utf8_lossy(&initialized.stderr)
    );
    let after = Command::new("git")
        .current_dir(&root)
        .args(["status", "--porcelain"])
        .output()
        .unwrap()
        .stdout;
    assert_eq!(after, before);
    assert!(!root.join("truespec/config/project.json").exists());

    assert!(
        Command::new(CLI)
            .args(["down", "--json"])
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", &state)
            .env("XDG_DATA_HOME", &data)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn init_installs_and_protects_the_complete_opencode_bundle() {
    let fixture = tempfile::tempdir().unwrap();
    let fixture_root = fixture.path().canonicalize().unwrap();
    let root = fixture_root.join("workspace");
    fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, "guide.md", "# Guide\n");
    let config = fixture_root.join("config");
    let state = fixture_root.join("state");
    let data = fixture_root.join("data");
    let home = fixture_root.join("home");
    let install = |force| {
        let mut command = Command::new(CLI);
        command
            .current_dir(&root)
            .args(["init", "--source", "markdown", "--integration", "opencode"])
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", &state)
            .env("XDG_DATA_HOME", &data)
            .env("TRUESPEC_SERVICE_PORT", "0")
            .env("PATH", "");
        if force {
            command.arg("--force");
        }
        command.output().unwrap()
    };
    let first = install(false);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let plugin = config.join("opencode/plugins/truespec/index.ts");
    let skill = config.join("opencode/skills/truespec-review/SKILL.md");
    let generated_plugin = fs::read_to_string(&plugin).unwrap();
    let generated_skill = fs::read_to_string(&skill).unwrap();
    assert!(!generated_plugin.contains("__TRUESPEC_INSTALLED_BINARY__"));
    assert!(generated_plugin.contains("const PROTOCOL = 3"));
    assert!(!generated_plugin.contains("\"serve\""));
    assert!(!generated_plugin.contains("viewerByWorkspace"));
    assert!(generated_plugin.contains("output.url"));
    assert!(generated_plugin.contains("connection_id: output.connection_id"));
    assert!(!generated_plugin.contains("{ ...output, sessionID"));
    assert!(generated_plugin.contains("`[Local](${local.href})`"));
    assert!(generated_plugin.contains("`[Tailnet](${url.href}) · [Local](${local.href})`"));
    assert!(generated_plugin.contains("<truespec_review_links>"));
    assert!(generated_plugin.contains("Starting TrueSpec review..."));
    assert!(generated_plugin.contains("kind: \"review_start\""));
    assert!(generated_plugin.contains("...prompt"));
    assert!(generated_plugin.contains("delivery,"));
    assert!(generated_plugin.contains("resume: false"));
    assert!(generated_plugin.contains("ctx.session.prompt"));
    assert!(generated_plugin.contains("ctx.session.synthetic"));
    assert!(!generated_plugin.contains("ctx.session.create"));
    assert!(!generated_plugin.contains("parentID: sessionID"));
    assert!(!generated_plugin.contains("source: \"subagent\""));
    assert!(!generated_plugin.contains("childID: child.id"));
    assert!(!generated_plugin.contains("msg_truespec_links_"));
    assert!(!generated_plugin.contains("TrueSpec review:"));
    assert!(!generated_plugin.contains("openBrowser"));
    assert!(!generated_plugin.contains("xdg-open"));
    assert!(!generated_plugin.contains("explorer.exe"));
    assert!(generated_plugin.contains("truespec init --integration opencode --force"));
    assert!(
        generated_plugin.contains(&Path::new(CLI).canonicalize().unwrap().display().to_string())
    );
    assert!(generated_skill.contains("name: truespec-review"));
    assert!(generated_skill.contains("Do not invoke TrueSpec transport commands yourself."));
    assert!(install(false).status.success());

    fs::remove_file(&skill).unwrap();
    assert!(install(false).status.success());
    assert_eq!(fs::read_to_string(&skill).unwrap(), generated_skill);
    assert_eq!(fs::read_to_string(&plugin).unwrap(), generated_plugin);

    fs::remove_file(&skill).unwrap();
    fs::write(&plugin, "// user-owned plugin\n").unwrap();
    let protected = install(false);
    assert!(!protected.status.success());
    assert!(!skill.exists());
    assert_eq!(
        fs::read_to_string(&plugin).unwrap(),
        "// user-owned plugin\n"
    );
    let replaced = install(true);
    assert!(replaced.status.success());
    assert_eq!(fs::read_to_string(&plugin).unwrap(), generated_plugin);
    assert_eq!(fs::read_to_string(&skill).unwrap(), generated_skill);

    fs::write(&skill, "user-owned skill\n").unwrap();
    assert!(!install(false).status.success());
    assert_eq!(fs::read_to_string(&skill).unwrap(), "user-owned skill\n");
    assert!(install(true).status.success());
    assert_eq!(fs::read_to_string(&skill).unwrap(), generated_skill);
    assert!(
        Command::new(CLI)
            .args(["down", "--json"])
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("XDG_STATE_HOME", &state)
            .env("XDG_DATA_HOME", &data)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn init_refuses_older_state_and_resets_it_only_when_explicit() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    fs::create_dir(root.join(".git")).unwrap();
    write(root, "docs/guide.md", "# Guide\n");
    fs::create_dir_all(root.join("truespec/.state")).unwrap();
    let database = root.join("truespec/.state/review.sqlite3");
    let legacy = rusqlite::Connection::open(&database).unwrap();
    legacy
        .execute_batch(include_str!("../src/schema.sql"))
        .unwrap();
    legacy
        .execute(
            "INSERT INTO sessions (id, started_at) VALUES ('old-review', 1)",
            [],
        )
        .unwrap();
    drop(legacy);
    let args = [
        "init",
        "--source",
        "markdown",
        "--source-path",
        "docs",
        "--integration",
        "opencode",
    ];
    let refused = configured_command(root, &args).output().unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("init --reset-state"));
    let legacy = rusqlite::Connection::open(&database).unwrap();
    assert_eq!(
        legacy
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        legacy
            .query_row("SELECT id FROM sessions", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "old-review"
    );
    drop(legacy);

    let mut reset_args = args.to_vec();
    reset_args.push("--reset-state");
    let reset = configured_command(root, &reset_args).output().unwrap();
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    assert!(String::from_utf8_lossy(&reset.stderr).contains("permanently deleted"));
    let fresh = rusqlite::Connection::open(&database).unwrap();
    assert_eq!(
        fresh
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert_eq!(
        fresh
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        fresh
            .query_row("SELECT COUNT(*) FROM workspace_identity", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
        1
    );
    drop(fresh);
    command(root, &["down", "--json"], true);
}

#[test]
fn previously_saved_section_drafts_can_still_be_submitted() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    write(root, "guide.md", "# Guide\n\nOriginal context.");
    let mut viewer = Viewer::start(root, "markdown", ".");
    let binding = attach(root, "saved-section-chat");
    let docs = viewer.get("/api/documents");
    let document_id = doc_id(&docs, "guide.md");
    let revision = viewer.get(&format!("/api/documents/{document_id}"))["revision"].clone();
    let anchor = json!({
        "path": "guide.md", "revision": revision, "heading": ["Guide"],
        "quote": null, "before": "", "after": "Original context.", "source_range": { "start": 0, "end": 26 },
        "original": { "kind": "section", "heading": "guide" }, "unique": true,
    });
    let comment_id = Uuid::new_v4().to_string();
    let db = rusqlite::Connection::open(root.join("truespec/.state/review.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO comments (id, document_id, body, anchor) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            comment_id,
            document_id,
            "A saved section draft.",
            anchor.to_string()
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO review_feed (kind, reference_id) VALUES ('comment', ?1)",
        [&comment_id],
    )
    .unwrap();
    assert_eq!(
        viewer.board()["comments"][0]["location"]["target"]["kind"],
        "section"
    );
    viewer.post(
        &viewer.api("/submit"),
        200,
        json!({
            "key": Uuid::new_v4(), "end": true, "drafts": [{ "id": comment_id, "version": 1 }],
        }),
    );
    viewer.stop();
    assert_eq!(
        connector_poll(root, string(&binding["connection_id"]), "0")["items"][0]["original"]["original"]
            ["kind"],
        "section"
    );
}

#[test]
fn connector_accepts_a_maximum_size_reply_through_the_control_plane() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    write(root, "guide.md", "# Guide\n");
    let mut viewer = Viewer::start(root, "markdown", ".");
    let binding = attach(root, "large-reply-chat");
    let [document] = viewer
        .get("/api/documents")
        .as_array()
        .unwrap()
        .clone()
        .try_into()
        .unwrap();
    let comment = viewer.add(string(&document["id"]), 1, "Reply with the full result.");
    let submitted = viewer.post(
        &viewer.api("/submit"),
        200,
        json!({
            "key": Uuid::new_v4(),
            "end": true,
            "drafts": [{ "id": comment, "version": 1 }],
        }),
    );
    let envelope = connector_poll(root, string(&binding["connection_id"]), "0");
    command(
        root,
        &[
            "connector",
            "delivered",
            string(&submitted["batch_id"]),
            "--connection",
            string(&binding["connection_id"]),
            "--lease",
            string(&envelope["lease"]),
            "--receipt",
            "large-reply-receipt",
        ],
        true,
    );
    fs::write(root.join("large-reply.md"), "x".repeat(1024 * 1024)).unwrap();
    command(
        root,
        &[
            "connector",
            "respond",
            string(&submitted["batch_id"]),
            "--connection",
            string(&binding["connection_id"]),
            "--reply-id",
            "large-reply",
            "--body-file",
            "large-reply.md",
        ],
        true,
    );
    assert_eq!(
        viewer.board()["replies"][0]["body"].as_str().unwrap().len(),
        1024 * 1024
    );
    viewer.stop();
}

#[test]
fn connector_delivery_survives_a_temporarily_unavailable_source_tree() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    write(root, "docs/guide.md", "# Guide\n");
    let mut viewer = Viewer::start(root, "markdown", "docs");
    let binding = attach(root, "source-outage-chat");
    let docs = viewer.get("/api/documents");
    let comment = viewer.add(
        doc_id(&docs, "docs/guide.md"),
        1,
        "Handle this during an outage.",
    );
    let submitted = viewer.post(
        &viewer.api("/submit"),
        200,
        json!({
            "key": Uuid::new_v4(),
            "end": true,
            "drafts": [{ "id": comment, "version": 1 }],
        }),
    );
    viewer.stop();
    fs::rename(root.join("docs"), root.join("docs-offline")).unwrap();

    let first = connector_poll(root, string(&binding["connection_id"]), "0");
    command(
        root,
        &[
            "connector",
            "defer",
            string(&submitted["batch_id"]),
            "--connection",
            string(&binding["connection_id"]),
            "--lease",
            string(&first["lease"]),
            "--retry-after",
            "1",
        ],
        true,
    );
    std::thread::sleep(Duration::from_millis(1_100));
    let retried = connector_poll(root, string(&binding["connection_id"]), "2");
    command(
        root,
        &[
            "connector",
            "delivered",
            string(&submitted["batch_id"]),
            "--connection",
            string(&binding["connection_id"]),
            "--lease",
            string(&retried["lease"]),
            "--receipt",
            "source-outage-receipt",
        ],
        true,
    );
    write(
        root,
        "source-outage-reply.md",
        "Handled while the source was unavailable.\n",
    );
    command(
        root,
        &[
            "connector",
            "respond",
            string(&submitted["batch_id"]),
            "--connection",
            string(&binding["connection_id"]),
            "--reply-id",
            "source-outage-reply",
            "--body-file",
            "source-outage-reply.md",
        ],
        true,
    );

    fs::rename(root.join("docs-offline"), root.join("docs")).unwrap();
    let mut restored = Viewer::start(root, "markdown", "docs");
    assert_eq!(
        restored.board()["replies"][0]["body"],
        "Handled while the source was unavailable.\n"
    );
    restored.stop();
}

#[test]
fn a_versioned_connector_owns_its_batches_across_review_rounds() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let path = "openspec/specs/reader/spec.md";
    write(root, path, "# Reader\n\nOriginal text.\n");
    fs::create_dir(root.join(".git")).unwrap();
    let mut viewer = Viewer::start(root, "openspec", "openspec");
    let docs = viewer.get("/api/documents");
    let id = doc_id(&docs, path);
    let add_and_submit = |body: &str, end: bool| {
        let item = viewer.add(id, 3, body);
        viewer.post(
            &viewer.api("/submit"),
            200,
            json!({
                "key": Uuid::new_v4(), "end": end, "drafts": [{ "id": item, "version": 1 }],
            }),
        )
    };
    let manual = add_and_submit("Originally sent to the manual inbox.", false);
    let attach = |cwd: &Path, destination: &str, success| {
        command(
            cwd,
            &[
                "connector",
                "--protocol",
                "3",
                "attach",
                "--kind",
                "test-harness",
                "--destination",
                destination,
                "--label",
                "Test Harness",
            ],
            success,
        )
    };
    let binding: Value = serde_json::from_str(&attach(root, "test-chat", true)).unwrap();
    assert_eq!(binding["protocol_version"], 3);
    assert_eq!(binding["review_id"], viewer.review);
    let stale = configured_command(
        root,
        &[
            "connector",
            "--protocol",
            "2",
            "attach",
            "--kind",
            "test-harness",
            "--destination",
            "stale-chat",
            "--label",
            "Test Harness",
        ],
    )
    .output()
    .unwrap();
    assert!(!stale.status.success());
    assert!(
        String::from_utf8_lossy(&stale.stderr)
            .contains("truespec init --integration opencode --force")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&attach(root, "test-chat", true)).unwrap(),
        binding
    );
    attach(root, "another-chat", false);
    command(
        root,
        &[
            "connector",
            "--protocol",
            "22",
            "poll",
            "--connection",
            "any",
            "--wait",
            "0",
        ],
        false,
    );
    let nested = root.join("nested-checkout");
    fs::create_dir_all(nested.join(".git")).unwrap();
    let lazy: Value = serde_json::from_str(&attach(&nested, "test-chat", true)).unwrap();
    assert!(nested.join("truespec/.state/review.sqlite3").is_file());
    assert!(!nested.join("truespec/config/project.json").exists());
    assert!(
        fs::read_to_string(nested.join(".git/info/exclude"))
            .unwrap()
            .contains("/truespec/.state/")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&attach(&nested, "test-chat", true)).unwrap(),
        lazy
    );

    let connection = string(&binding["connection_id"]);
    let connector_poll = |seconds| {
        serde_json::from_str::<Value>(&command(
            root,
            &[
                "connector",
                "poll",
                "--connection",
                connection,
                "--wait",
                seconds,
            ],
            true,
        ))
        .unwrap()
    };
    let record = |incoming: &Value, lease: &str, receipt: &str, success| {
        command(
            root,
            &[
                "connector",
                "delivered",
                string(&incoming["batch_id"]),
                "--connection",
                connection,
                "--lease",
                lease,
                "--receipt",
                receipt,
            ],
            success,
        )
    };
    assert_eq!(viewer.board()["review"]["connector"], "Test Harness");
    assert!(!viewer.board().to_string().contains("test-chat"));
    let adopted = connector_poll("0");
    assert_eq!(adopted["batch_id"], manual["batch_id"]);
    let adopted_id = string(&adopted["batch_id"]);
    record(&adopted, string(&adopted["lease"]), "adopted-message", true);
    write(root, "adopted-reply.md", "Handled adopted feedback.\n");
    command(
        root,
        &[
            "connector",
            "respond",
            adopted_id,
            "--connection",
            connection,
            "--reply-id",
            "adopted-agent-message",
            "--body-file",
            "adopted-reply.md",
        ],
        true,
    );
    assert_eq!(viewer.board()["comments"][0]["delivery"], "replied");
    assert_eq!(connector_poll("0")["event"], "idle");
    let first = add_and_submit("Clarify the first revision.", false);
    let first_attempt = connector_poll("0");
    assert_eq!(first_attempt["batch_id"], first["batch_id"]);
    assert_eq!(first_attempt["session_ended"], false);
    let first_id = string(&first_attempt["batch_id"]);
    let expired_lease = string(&first_attempt["lease"]);
    command(
        root,
        &[
            "connector",
            "defer",
            first_id,
            "--connection",
            connection,
            "--lease",
            expired_lease,
            "--retry-after",
            "1",
        ],
        true,
    );
    assert_eq!(viewer.board()["comments"][1]["delivery"], "connector_retry");

    write(
        root,
        path,
        "# Reader\n\nUpdated Markdown in the same review.\n",
    );
    let next_revision = viewer.get(&format!("/api/documents/{id}"))["revision"].clone();
    assert_ne!(
        next_revision,
        first_attempt["items"][0]["source"]["revision"]
    );
    let second = add_and_submit("Clarify the second revision.", true);
    assert_eq!(viewer.board()["review"]["ended"], true);
    let retry = connector_poll("5");
    assert_eq!(retry["batch_id"], first["batch_id"]);
    assert_eq!(retry["attempt"], 2);
    assert_eq!(retry["items"], first_attempt["items"]);

    record(&retry, expired_lease, "first-message", false);
    let lease = string(&retry["lease"]);
    record(&retry, lease, "first-message", true);
    record(&retry, lease, "first-message", true);
    record(&retry, lease, "different-receipt", false);
    write(root, "agent-reply.md", "Updated the first revision.\n");
    command(
        root,
        &[
            "connector",
            "respond",
            first_id,
            "--connection",
            connection,
            "--reply-id",
            "agent-message-1",
            "--body-file",
            "agent-reply.md",
        ],
        true,
    );
    command(
        root,
        &[
            "connector",
            "respond",
            first_id,
            "--connection",
            connection,
            "--reply-id",
            "agent-message-1",
            "--body-file",
            "agent-reply.md",
        ],
        true,
    );
    assert_eq!(
        viewer.board()["replies"][1]["body"],
        "Updated the first revision.\n"
    );
    assert_eq!(
        viewer.board()["replies"][1]["comment_ids"][0],
        first_attempt["items"][0]["comment_id"]
    );
    assert_eq!(viewer.board()["comments"][1]["delivery"], "replied");
    write(root, "other-reply.md", "A different response.\n");
    command(
        root,
        &[
            "connector",
            "respond",
            first_id,
            "--connection",
            connection,
            "--reply-id",
            "agent-message-2",
            "--body-file",
            "other-reply.md",
        ],
        false,
    );
    let final_batch = connector_poll("0");
    assert_eq!(final_batch["batch_id"], second["batch_id"]);
    assert_eq!(final_batch["review_id"], viewer.review);
    assert_eq!(final_batch["session_ended"], true);
    assert_eq!(final_batch["items"][0]["source"]["revision"], next_revision);
    record(
        &final_batch,
        string(&final_batch["lease"]),
        "final-message",
        true,
    );
    command(
        root,
        &[
            "connector",
            "respond",
            string(&final_batch["batch_id"]),
            "--connection",
            connection,
            "--reply-id",
            "agent-message-3",
            "--body-file",
            "other-reply.md",
        ],
        true,
    );
    assert_eq!(connector_poll("0")["event"], "ended");
    assert_eq!(viewer.board()["replies"].as_array().unwrap().len(), 3);
    assert_eq!(viewer.board()["comments"][1]["delivery"], "replied");
    assert_eq!(viewer.board()["comments"][1]["resolved"], false);
    viewer.post(&viewer.api("/new"), 409, json!({}));
    let next: Value = serde_json::from_str(&attach(root, "another-chat", true)).unwrap();
    assert_ne!(next["review_id"], binding["review_id"]);
    assert_eq!(connector_poll("0")["event"], "ended");
    viewer.stop();
}
