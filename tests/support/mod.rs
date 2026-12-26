use std::net::SocketAddr;

use anyhow::{Result, ensure};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Debug)]
pub struct Captured {
    pub method: String,
    pub target: String,
    pub body: Vec<u8>,
    headers: Vec<(String, String)>,
}

impl Captured {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Accept exactly one HTTP/1.1 request, capture its wire representation, then reply.
pub async fn start_server(response: String) -> Result<(SocketAddr, JoinHandle<Result<Captured>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    Ok((addr, tokio::spawn(capture(listener, response))))
}

async fn capture(listener: TcpListener, response: String) -> Result<Captured> {
    let (stream, _) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept()).await??;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    ensure!(!target.is_empty(), "invalid request line: {line:?}");

    let mut headers = Vec::new();
    let mut length = 0;
    let mut chunked = false;
    loop {
        line.clear();
        ensure!(reader.read_line(&mut line).await? != 0, "incomplete request headers");
        if line == "\r\n" {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("malformed header: {line:?}"))?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse()?;
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
        headers.push((name.to_string(), value.to_string()));
    }
    let body = if chunked {
        let mut body = Vec::new();
        loop {
            line.clear();
            ensure!(reader.read_line(&mut line).await? != 0, "incomplete chunk size line");
            let size_hex = line
                .trim_end_matches(['\r', '\n'])
                .split(';')
                .next()
                .unwrap_or_default()
                .trim();
            let size = usize::from_str_radix(size_hex, 16)?;
            if size == 0 {
                loop {
                    line.clear();
                    ensure!(reader.read_line(&mut line).await? != 0, "incomplete chunk trailer");
                    if line == "\r\n" {
                        break;
                    }
                }
                break;
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..]).await?;
            let mut crlf = [0u8; 2];
            reader.read_exact(&mut crlf).await?;
            ensure!(&crlf == b"\r\n", "missing CRLF after chunk payload");
        }
        body
    } else {
        let mut body = vec![0; length];
        reader.read_exact(&mut body).await?;
        body
    };
    reader.get_mut().write_all(response.as_bytes()).await?;
    reader.get_mut().shutdown().await?;
    Ok(Captured {
        method,
        target,
        body,
        headers,
    })
}
