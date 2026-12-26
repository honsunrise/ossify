mod support;

use std::collections::BTreeMap;
use std::net::SocketAddr;

use anyhow::Result;
use http::StatusCode;
use ossify::ops::object::base::{PostObjectFile, PostObjectOperations};
use ossify::{Client, Error, UrlStyle};
use support::start_server;

fn client(addr: SocketAddr) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(format!("http://{addr}"))
        .region("cn-hangzhou")
        .bucket("examplebucket")
        .url_style(UrlStyle::CName)
        .access_key_id("test")
        .access_key_secret("test")
        .build()?)
}

#[tokio::test]
async fn form_upload_keeps_file_last_and_returns_created_response() -> Result<()> {
    let body = "<PostResponse><Key>dir/object</Key></PostResponse>";
    let reply = format!(
        "HTTP/1.1 201 Created\r\nx-oss-version-id: v42\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (addr, captured) = start_server(reply).await?;
    let fields = BTreeMap::from([
        ("key".into(), "dir/object".into()),
        ("policy".into(), "b64-policy".into()),
    ]);
    let file = PostObjectFile::bytes(&b"\x00\xffupload"[..]).file_name("sample.bin");
    let response = client(addr)?.post_object(fields, file).await?;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.headers()["x-oss-version-id"], "v42");
    assert_eq!(response.text().await?, body);

    let request = captured.await??;
    assert_eq!((&*request.method, &*request.target), ("POST", "/"));
    assert!(request.header("authorization").is_none());
    let boundary = request
        .header("content-type")
        .unwrap()
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap();
    let mut last_part = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.bin\"\r\n\r\n"
    )
    .into_bytes();
    last_part.extend_from_slice(b"\x00\xffupload");
    last_part.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let fields = std::str::from_utf8(
        request
            .body
            .strip_suffix(last_part.as_slice())
            .expect("file must be last"),
    )?;
    assert!(fields.contains("name=\"key\"\r\n\r\ndir/object\r\n"));
    assert!(fields.contains("name=\"policy\"\r\n\r\nb64-policy\r\n"));
    Ok(())
}

#[tokio::test]
async fn form_redirect_is_visible_only_when_requested() -> Result<()> {
    let location = "https://example.invalid/complete";
    let response = format!(
        "HTTP/1.1 303 See Other\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    for opted_in in [false, true] {
        let (addr, captured) = start_server(response.clone()).await?;
        let mut fields = BTreeMap::from([("key".into(), "object".into())]);
        if opted_in {
            fields.insert("success_action_redirect".into(), location.into());
        }
        let result = client(addr)?
            .post_object(fields, PostObjectFile::text("upload"))
            .await;
        if opted_in {
            let reply = result?;
            assert_eq!(reply.status(), StatusCode::SEE_OTHER);
            assert_eq!(reply.headers()["location"], location);
        } else {
            assert!(matches!(
                result,
                Err(Error::ApiError {
                    status_code: StatusCode::SEE_OTHER,
                    ..
                })
            ));
        }
        captured.await??;
    }
    Ok(())
}

#[tokio::test]
async fn streaming_form_upload_decodes_chunked_payload_with_file_last() -> Result<()> {
    let body = "<PostResponse><Key>dir/stream.bin</Key></PostResponse>";
    let reply = format!(
        "HTTP/1.1 201 Created\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (addr, captured) = start_server(reply).await?;
    let fields = BTreeMap::from([
        ("key".into(), "dir/stream.bin".into()),
        ("policy".into(), "b64-stream-policy".into()),
    ]);
    let chunks: Vec<std::io::Result<bytes::Bytes>> = vec![
        Ok(bytes::Bytes::from_static(b"\x00chunk-one-")),
        Ok(bytes::Bytes::from_static(b"chunk-two-")),
        Ok(bytes::Bytes::from_static(b"\xffchunk-three")),
    ];
    let file = PostObjectFile::stream(reqwest::Body::wrap_stream(futures::stream::iter(chunks)))
        .file_name("stream.bin");
    let response = client(addr)?.post_object(fields, file).await?;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.text().await?, body);

    let request = captured.await??;
    assert_eq!((&*request.method, &*request.target), ("POST", "/"));
    assert!(
        request
            .header("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked")),
        "expected chunked transfer encoding for unknown-length stream"
    );
    let boundary = request
        .header("content-type")
        .unwrap()
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap();
    let mut last_part = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"stream.bin\"\r\n\r\n"
    )
    .into_bytes();
    last_part.extend_from_slice(b"\x00chunk-one-chunk-two-\xffchunk-three");
    last_part.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let prefix = std::str::from_utf8(
        request
            .body
            .strip_suffix(last_part.as_slice())
            .expect("streamed file part must arrive intact and last"),
    )?;
    assert!(prefix.contains("name=\"key\"\r\n\r\ndir/stream.bin\r\n"));
    assert!(prefix.contains("name=\"policy\"\r\n\r\nb64-stream-policy\r\n"));
    Ok(())
}
