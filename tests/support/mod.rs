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
    let (stream, _) = listener.accept().await?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    ensure!(!target.is_empty(), "invalid request line: {line:?}");

    let mut headers = Vec::new();
    let mut length = 0;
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
        }
        headers.push((name.to_string(), value.to_string()));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    reader.get_mut().write_all(response.as_bytes()).await?;
    reader.get_mut().shutdown().await?;
    Ok(Captured {
        method,
        target,
        body,
        headers,
    })
}
