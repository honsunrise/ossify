use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use http::StatusCode;
use http::header::{HeaderMap, HeaderValue};
use ossify::ops::object::base::DeleteObjectOperations;
use ossify::{Client, Error, UrlStyle};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;

const CHILD_ENDPOINT: &str = "OSSIFY_TEST_RRSA_ENDPOINT";

#[tokio::test]
async fn default_rrsa_separates_sts_and_oss_redirects() -> Result<()> {
    // Run the real default credential chain in a child with its own environment.
    if let Ok(endpoint) = std::env::var(CHILD_ENDPOINT) {
        return check_default_chain(endpoint).await;
    }

    let token_file = std::env::temp_dir().join(format!("ossify-oidc-{}", uuid::Uuid::new_v4()));
    tokio::fs::write(&token_file, "test-oidc-token").await?;
    let result = async {
        for sts_redirect in [false, true] {
            verify_scenario(&token_file, sts_redirect).await?;
        }
        Ok(())
    }
    .await;
    tokio::fs::remove_file(token_file).await?;
    result
}

async fn check_default_chain(endpoint: String) -> Result<()> {
    let mut headers = HeaderMap::new();
    headers.insert("x-test-context", HeaderValue::from_static("rrsa-test"));
    let client = Client::builder()
        .endpoint(endpoint)
        .region("cn-hangzhou")
        .bucket("test-bucket")
        .url_style(UrlStyle::Path)
        .http_timeout(Duration::from_secs(5))
        .default_headers(headers)
        .build()?;

    let result = client.delete_object("test-key", None).await;
    let sts_endpoint = std::env::var("ALIBABA_CLOUD_STS_ENDPOINT")?;
    if !sts_endpoint.ends_with("/redirect") {
        result?;
        return Ok(());
    }

    match result {
        Err(Error::ApiError {
            status_code: StatusCode::TEMPORARY_REDIRECT,
            ..
        }) => Ok(()),
        other => bail!("expected the OSS redirect, got {other:?}"),
    }
}

async fn verify_scenario(token_file: &Path, sts_redirect: bool) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    let sts_path = if sts_redirect { "/redirect" } else { "/sts" };
    let sts_endpoint = format!("{endpoint}{sts_path}");

    let mut command = Command::new(std::env::current_exe()?);
    command
        .kill_on_drop(true)
        .args(["--exact", "default_rrsa_separates_sts_and_oss_redirects"])
        .env_clear()
        .env("NO_PROXY", "127.0.0.1")
        .env(CHILD_ENDPOINT, &endpoint)
        .env("ALIBABA_CLOUD_ROLE_ARN", "test-role")
        .env("ALIBABA_CLOUD_OIDC_PROVIDER_ARN", "test-provider")
        .env("ALIBABA_CLOUD_OIDC_TOKEN_FILE", token_file)
        .env("ALIBABA_CLOUD_STS_ENDPOINT", sts_endpoint);
    let child = async {
        let output = command.output().await?;
        ensure!(
            output.status.success(),
            "RRSA child failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    };

    let requests = serve_requests(listener, sts_redirect);
    let exchange = async { tokio::try_join!(requests, child) };
    tokio::time::timeout(Duration::from_secs(10), exchange).await??;
    Ok(())
}

async fn serve_requests(listener: TcpListener, redirect: bool) -> Result<()> {
    if redirect {
        let response = concat!(
            "HTTP/1.1 307 Temporary Redirect\r\n",
            "Location: /sts\r\n",
            "Content-Length: 0\r\n",
            "Connection: close\r\n\r\n",
        );
        reply(&listener, "POST /redirect HTTP/1.1", response).await?;
    }
    let body = r#"{
        "Credentials": {
            "AccessKeyId": "test-ak",
            "AccessKeySecret": "test-sk",
            "SecurityToken": "test-session",
            "Expiration": "2099-01-01T00:00:00Z"
        }
    }"#;
    let sts_response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len(),
    );
    reply(&listener, "POST /sts HTTP/1.1", &sts_response).await?;
    let oss_response = if redirect {
        concat!(
            "HTTP/1.1 307 Temporary Redirect\r\n",
            "Location: /unexpected\r\n",
            "Content-Length: 0\r\n",
            "Connection: close\r\n\r\n",
        )
    } else {
        "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
    };
    reply(&listener, "DELETE /test-bucket/test-key HTTP/1.1", oss_response).await
}

async fn reply(listener: &TcpListener, expected_request: &str, response: &str) -> Result<()> {
    let (stream, _) = listener.accept().await?;
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await?;
    ensure!(line.trim_end() == expected_request, "unexpected request: {line:?}");

    let mut content_length = 0;
    let mut got_default_header = false;
    loop {
        line.clear();
        ensure!(stream.read_line(&mut line).await? != 0, "incomplete HTTP request");
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse()?;
            } else if name.eq_ignore_ascii_case("x-test-context") {
                got_default_header = value.trim() == "rrsa-test";
            }
        }
    }
    let mut body = vec![0; content_length];
    stream.read_exact(&mut body).await?;
    ensure!(got_default_header, "default header missing from {expected_request}");
    stream.get_mut().write_all(response.as_bytes()).await?;
    Ok(())
}
