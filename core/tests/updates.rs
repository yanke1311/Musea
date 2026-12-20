use musea_core::{
    UpdateInfo,
    update::{check_update, download_update},
};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

// SHA256 of "abc".
const DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn fixture(responses: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = String::new();
            for line in BufReader::new(&stream).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                request.push_str(&line.to_lowercase());
                request.push('\n');
            }
            requests.push(request);
            write!(stream, "HTTP/1.1 {response}").unwrap();
        }
        requests
    });
    (url, handle)
}

fn reply(body: &str) -> String {
    format!(
        "200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn manifest() -> String {
    reply(
        &json!({"tag_name":"v1.10.0","draft":false,"prerelease":false,"body":"更新说明",
        "assets":[{"name":"Musea-1.10.0-android.apk","state":"uploaded","size":3,
        "digest":format!("sha256:{DIGEST}")}]})
        .to_string(),
    )
}

#[test]
fn manifest_first_and_api_fallback() {
    for fallback in [false, true] {
        let mut responses = vec![manifest()];
        if fallback {
            responses.insert(0, reply("<html>"));
        }
        let (url, requests) = fixture(responses);
        let info = check_update("1.9.0", "android.apk", &url).unwrap();
        assert_eq!(info.digest, DIGEST);
        assert_eq!(info.notes, "更新说明");
        let requests = requests.join().unwrap();
        assert!(requests[0].starts_with("get /latest.json "));
        if fallback {
            assert!(requests[1].starts_with("get /api "));
        }
    }
}

#[test]
fn reports_exhausted_quota() {
    let (url, _) = fixture(vec![
        reply("{}"),
        "403 Forbidden\r\nX-RateLimit-Remaining: 0\r\nContent-Length: 0\r\n\r\n".into(),
    ]);
    assert!(
        check_update("1.9.0", "android.apk", &url)
            .unwrap_err()
            .contains("额度")
    );
}

fn package() -> UpdateInfo {
    UpdateInfo {
        version: "1.10.0".into(),
        name: "Musea-1.10.0-android.apk".into(),
        size: 3,
        digest: DIGEST.into(),
        ..Default::default()
    }
}

#[test]
fn resumes_partial_or_restarts_when_range_ignored() {
    for response in [
        "206 Partial Content\r\nContent-Range: bytes 1-2/3\r\nContent-Length: 2\r\n\r\nbc".into(),
        reply("abc"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("download.part");
        let (url, requests) = fixture(vec![
            "200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\na".into(),
            response,
        ]);
        download_update(&package(), path.to_str().unwrap(), &url).unwrap();
        assert!(requests.join().unwrap()[1].contains("range: bytes=1-"));
        assert_eq!(fs::read(path).unwrap(), b"abc");
    }
}

#[test]
fn rejects_bad_digest_and_unexpected_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.part");
    let (url, _) = fixture(vec![reply("bad")]);
    assert!(
        download_update(&package(), path.to_str().unwrap(), &url)
            .unwrap_err()
            .contains("校验")
    );
    assert!(!path.exists());
    fs::write(&path, b"a").unwrap();
    let (url, _) = fixture(vec![
        "206 Partial Content\r\nContent-Range: bytes 0-1/3\r\nContent-Length: 2\r\n\r\nab".into(),
    ]);
    assert!(
        download_update(&package(), path.to_str().unwrap(), &url)
            .unwrap_err()
            .contains("续传")
    );
    assert_eq!(fs::read(path).unwrap(), b"a");
}

#[test]
#[ignore = "requires a published Musea release and GitHub connectivity"]
fn public_release_is_discoverable() {
    let info = check_update("0.0.0", "windows-x64-setup.exe", "").unwrap();
    assert!(!info.version.is_empty());
    println!(
        "Latest version {}, verified metadata for {} bytes",
        info.version, info.size
    );
}

#[test]
fn joins_bounded_ranges_without_consuming_retry_budget() {
    const BLOCK: usize = 4 * 1024 * 1024;
    let body = "a".repeat(3 * BLOCK + 1);
    let digest = ring::digest::digest(&ring::digest::SHA256, body.as_bytes());
    let mut info = package();
    info.size = body.len() as u64;
    info.digest = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let mut replies = vec![];
    for start in (0..body.len()).step_by(BLOCK) {
        let end = (start + BLOCK).min(body.len());
        replies.push(format!("206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",end-1, body.len(), end-start, &body[start..end]));
    }
    let (url, requests) = fixture(replies);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("download.part");
    download_update(&info, file.to_str().unwrap(), &url).unwrap();
    let requests = requests.join().unwrap();
    assert!(requests[0].contains("range: bytes=0-4194303"));
    assert!(requests[3].contains("range: bytes=12582912-12582912"));
    assert_eq!(fs::metadata(file).unwrap().len(), info.size);
}
