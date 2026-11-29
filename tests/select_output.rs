mod support;

use anyhow::Result;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures::StreamExt;
use md5::{Digest, Md5};
use ossify::ops::object::select::{
    JsonInputSerialization,
    JsonType,
    SelectFrame,
    SelectObjectOps,
    SelectRequest,
};
use ossify::{Client, UrlStyle};
use support::start_server;

#[tokio::test]
async fn raw_select_follows_the_response_header_for_csv_and_json() -> Result<()> {
    for (format, mut query) in [
        (
            "csv",
            SelectRequest::new_csv("select * from ossobject", Default::default(), Default::default()),
        ),
        (
            "json",
            SelectRequest::new_json(
                "select * from ossobject",
                JsonInputSerialization {
                    json_type: JsonType::Lines,
                    range: None,
                    parse_json_number_as_string: None,
                },
                Default::default(),
            ),
        ),
    ] {
        // CSV leaves the mode up to OSS; JSON explicitly requests unframed output.
        if format == "json" {
            query.output_serialization.output_raw_data = Some(true);
        }
        let reply = "HTTP/1.1 206 Partial Content\r\nx-oss-select-output-raw: TRUE\r\nContent-Length: 4\r\nConnection: close\r\n\r\nrow\n";
        let (addr, capture) = start_server(reply.into()).await?;
        let client = Client::builder()
            .endpoint(format!("http://{addr}"))
            .region("cn-hangzhou")
            .bucket("data")
            .url_style(UrlStyle::Path)
            .access_key_id("test")
            .access_key_secret("test")
            .build()?;
        let mut stream = client.select_object("source", query).await?;
        let mut result = Vec::new();
        while let Some(item) = stream.next().await {
            let SelectFrame::Raw(chunk) = item? else {
                anyhow::bail!("raw body was treated as a frame")
            };
            result.extend_from_slice(&chunk);
        }
        assert_eq!(result, b"row\n");
        let req = capture.await??;
        assert_eq!(req.method, "POST");
        assert_eq!(req.target, format!("/data/source?x-oss-process={format}%2Fselect"));
        let expected_md5 = STANDARD.encode(Md5::digest(&req.body));
        assert_eq!(req.header("content-md5"), Some(expected_md5.as_str()));
    }
    Ok(())
}
