//! Wire-format regression tests for `WriteGetObjectResponse`.
//!
//! The callback is sent to the Function Compute event's `outputRoute`, which is
//! also the endpoint of the dedicated client. These tests assert the exact
//! request line, root path, valueless query, host/route binding, forwarding
//! headers, payload length and non-success handling.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, ensure};
use http::StatusCode;
use ossify::ops::bucket::object_fc_access_point::{
    WriteGetObjectResponseForwardHeaders,
    WriteGetObjectResponseOps,
};
use ossify::{Client, Error, UrlStyle};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const OK_RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

struct CapturedRequest {
    request_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn capture_request(listener: TcpListener, response: &'static [u8]) -> Result<CapturedRequest> {
    let (stream, _) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept()).await??;
    let mut reader = BufReader::new(stream);

    let mut request_line = String::new();
    ensure!(reader.read_line(&mut request_line).await? != 0, "missing request line");

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        ensure!(reader.read_line(&mut line).await? != 0, "incomplete headers");
        if line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').expect("malformed header");
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    let content_length: usize = headers
        .get("content-length")
        .expect("missing content-length")
        .parse()?;
    let mut body = vec![0; content_length];
    reader.read_exact(&mut body).await?;

    reader.get_mut().write_all(response).await?;
    Ok(CapturedRequest {
        request_line: request_line.trim_end().to_string(),
        headers,
        body,
    })
}

fn client(endpoint: &str) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(endpoint)
        .region("cn-hangzhou")
        // Service scope must ignore the bucket and address the regional host.
        .bucket("not-used-by-service-scope")
        .url_style(UrlStyle::Path)
        .http_timeout(Duration::from_secs(5))
        .access_key_id("test-ak")
        .access_key_secret("test-sk")
        .build()?)
}

fn header<'a>(request: &'a CapturedRequest, name: &str) -> &'a str {
    request
        .headers
        .get(name)
        .unwrap_or_else(|| panic!("missing header {name} in {:?}", request.headers))
}

#[tokio::test]
async fn write_get_object_response_wire_format() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = client(&format!("http://{address}"))?;

    let body = b"\x00\xffbinary\r\npayload".to_vec();
    let token = "OSSV1#token+with/slash=";
    let exchange = async {
        let request = client.write_get_object_response(
            token,
            206,
            body.clone(),
            Some(
                WriteGetObjectResponseForwardHeaders::new()
                    .accept_ranges("bytes")
                    .cache_control("no-cache")
                    .content_disposition("attachment")
                    .content_encoding("gzip")
                    .content_language("en")
                    .content_range("bytes 0-16/67589")
                    .content_type("application/octet-stream")
                    .etag("D41D8CD98F00B204E9800998ECF8****")
                    .expires("Fri, 10 Nov 2023 03:17:58 GMT")
                    .last_modified("Tue, 10 Oct 2023 03:17:58 GMT"),
            ),
        );
        let (captured, result) = tokio::join!(capture_request(listener, OK_RESPONSE), request);
        result?;
        captured
    };
    let captured = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "POST /?x-oss-write-get-object-response HTTP/1.1");
    assert_eq!(header(&captured, "host"), address);
    assert_eq!(header(&captured, "x-oss-request-route"), address);
    assert_eq!(header(&captured, "x-oss-request-token"), token);
    assert_eq!(header(&captured, "x-oss-fwd-status"), "206");
    assert_eq!(header(&captured, "x-oss-fwd-header-accept-ranges"), "bytes");
    assert_eq!(header(&captured, "x-oss-fwd-header-cache-control"), "no-cache");
    assert_eq!(header(&captured, "x-oss-fwd-header-content-disposition"), "attachment");
    assert_eq!(header(&captured, "x-oss-fwd-header-content-encoding"), "gzip");
    assert_eq!(header(&captured, "x-oss-fwd-header-content-language"), "en");
    assert_eq!(header(&captured, "x-oss-fwd-header-content-range"), "bytes 0-16/67589");
    assert_eq!(header(&captured, "x-oss-fwd-header-content-type"), "application/octet-stream");
    assert_eq!(header(&captured, "x-oss-fwd-header-etag"), "D41D8CD98F00B204E9800998ECF8****");
    assert_eq!(header(&captured, "x-oss-fwd-header-expires"), "Fri, 10 Nov 2023 03:17:58 GMT");
    assert_eq!(
        header(&captured, "x-oss-fwd-header-last-modified"),
        "Tue, 10 Oct 2023 03:17:58 GMT"
    );
    assert_eq!(header(&captured, "content-length"), body.len().to_string());
    assert!(!captured.headers.contains_key("x-oss-fwd-header-content-length"));
    assert!(!captured.headers.contains_key("content-type"));
    assert!(header(&captured, "authorization").starts_with("OSS4-HMAC-SHA256 Credential=test-ak/"));
    assert!(captured.headers.contains_key("x-oss-date"));
    assert_eq!(captured.body, body);
    Ok(())
}

#[tokio::test]
async fn empty_body_uses_zero_content_length_and_no_forward_headers() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = client(&format!("http://{address}"))?;

    let exchange = async {
        let request = client.write_get_object_response("token", 200, Vec::new(), None);
        let (captured, result) = tokio::join!(capture_request(listener, OK_RESPONSE), request);
        result?;
        captured
    };
    let captured = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "POST /?x-oss-write-get-object-response HTTP/1.1");
    assert_eq!(header(&captured, "x-oss-fwd-status"), "200");
    assert_eq!(header(&captured, "content-length"), "0");
    assert!(captured.body.is_empty());
    assert!(
        !captured
            .headers
            .keys()
            .any(|name| name.starts_with("x-oss-fwd-header-"))
    );
    Ok(())
}

#[tokio::test]
async fn non_success_and_redirect_statuses_are_returned_as_api_errors() -> Result<()> {
    let scenarios: [(&'static [u8], StatusCode); 2] = [
        (
            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            StatusCode::FORBIDDEN,
        ),
        (
            b"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/ignored\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            StatusCode::TEMPORARY_REDIRECT,
        ),
    ];

    for (response, expected) in scenarios {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?.to_string();
        let client = client(&format!("http://{address}"))?;

        let exchange = async {
            let request = client.write_get_object_response("token", 200, b"body".to_vec(), None);
            let (captured, result) = tokio::join!(capture_request(listener, response), request);
            captured?;
            result
        };
        let result = tokio::time::timeout(Duration::from_secs(10), exchange).await?;

        let is_expected_error = matches!(
            &result,
            Err(Error::ApiError {
                status_code,
                ..
            }) if *status_code == expected
        );
        assert!(is_expected_error, "expected {expected}, got {result:?}");
    }
    Ok(())
}

#[tokio::test]
async fn undocumented_forward_status_is_rejected_before_sending() -> Result<()> {
    let client = client("http://127.0.0.1:1")?;

    let result = client
        .write_get_object_response("token", 204, Vec::new(), None)
        .await;

    assert!(matches!(result, Err(Error::InvalidArgument(_))));
    Ok(())
}
