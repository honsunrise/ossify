# Ossify — Alibaba Cloud OSS SDK for Rust

[![Rust](https://img.shields.io/badge/rust-1.88%2B-brightgreen.svg)](https://www.rust-lang.org)
[![Crates.io](https://img.shields.io/crates/v/ossify.svg)](https://crates.io/crates/ossify)
[![Documentation](https://docs.rs/ossify/badge.svg)](https://docs.rs/ossify)
[![MIT/Apache-2 licensed](https://img.shields.io/crates/l/ossify.svg)](LICENSE-APACHE)

An asynchronous Rust SDK for Alibaba Cloud Object Storage Service (OSS), with
typed resource APIs, streaming object transfers, and OSS V4 signing.

## ✨ Highlights

- **Resource APIs** — classic [OSS operations](https://www.alibabacloud.com/help/en/oss/developer-reference/list-of-operations-by-function),
  [Vectors](https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/),
  [Tables](https://help.aliyun.com/zh/oss/developer-reference/tablebucket-api),
  [Agentic Buckets](https://help.aliyun.com/zh/oss/developer-reference/apis-for-oss-agentic-bucket),
  and [AI VibeFlow data pipelines](https://help.aliyun.com/zh/oss/developer-reference/data-pipeline-api).
- **🚀 reqwest-powered** — built on `reqwest` 0.13 with full async/await,
  streaming uploads/downloads, and `default-tls` enabled by default.
- **🔐 V4 signing + flexible credentials** — OSS V4 signature for both
  request signing and presigned URLs, with a default credentials chain
  covering explicit AK/SK, environment variables, and RRSA/OIDC for ACK.
- **Typed requests and responses** — import the operation traits for the
  resource you use. Modules under `ossify::ops` group related operations and
  their XML or JSON models.
- **Request encoding** — object keys and query parameters are escaped on the wire.
  Select constructors encode SQL; `b64_delimiter` encodes custom delimiters.

## 🚀 Quick start

The crates.io dependency below installs the latest published 0.4 release.
Examples using the APIs in [Unreleased](CHANGELOG.md#unreleased) require this checkout;
use `ossify = { path = "../ossify" }` in a sibling project until they are released.

```toml
[dependencies]
ossify = "0.4"
tokio = { version = "1", features = ["full"] }
bytes = "1"
```

### TLS features

The crate mirrors `reqwest`'s TLS feature names so downstream users can choose
their TLS backend directly:

```toml
# Default: enables reqwest's default-tls backend.
ossify = "0.4"

# Use reqwest with rustls and an included crypto provider.
ossify = { version = "0.4", default-features = false, features = ["rustls"] }

# Use rustls without selecting a crypto provider in this crate.
ossify = { version = "0.4", default-features = false, features = ["rustls-no-provider"] }

# Use the platform-native TLS backend.
ossify = { version = "0.4", default-features = false, features = ["native-tls"] }
```

Available TLS features are `default-tls`, `rustls`, `rustls-no-provider`,
`native-tls`, `native-tls-vendored`, `native-tls-no-alpn`, and
`native-tls-vendored-no-alpn`.

### Hello, OSS

```rust,no_run
use bytes::Bytes;
use ossify::Client;
use ossify::ops::object::base::{GetObjectOperations, GetObjectParams, PutObjectOperations};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder()
        .endpoint("https://oss-cn-hangzhou.aliyuncs.com")
        .region("cn-hangzhou")
        .bucket("my-bucket")
        .access_key_id("your-access-key-id")
        .access_key_secret("your-access-key-secret")
        .build()?;

    // Upload
    let put = client
        .put_object("hello.txt", Bytes::from_static(b"Hello, OSS!"), None)
        .await?;
    println!("ETag = {}", put.etag);

    // Download
    let body = client
        .get_object("hello.txt", GetObjectParams::new(), None)
        .await?;
    println!("{}", String::from_utf8_lossy(&body));

    Ok(())
}
```

## 📚 API coverage at a glance

Every entry below maps to one or more ready-to-call methods. Click
through to the module to discover the exact parameter and response types.

### Service-level (`ossify::ops::service`)

| Group                            | APIs                                                                                                                                                                                                            |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Regions & buckets                | `DescribeRegions`, `ListBuckets`                                                                                                                                                                                |
| User-level Anti-DDoS             | `InitUserAntiDDosInfo`, `UpdateUserAntiDDosInfo`, `GetUserAntiDDosInfo`                                                                                                                                         |
| User-level PublicAccessBlock     | `PutPublicAccessBlock`, `GetPublicAccessBlock`, `DeletePublicAccessBlock`                                                                                                                                       |
| Data redundancy                  | `ListUserDataRedundancyTransition`                                                                                                                                                                              |
| Resource Pool (`resource_pool/`) | Pool and bucket-group listing, requester and group QoS, pool/requester priority QoS |
| Batch jobs (`batch/`) | Create, describe and list jobs; update job priority or status |
| VibeFlow (`data_pipeline/`) | Put, get, list, delete, pause and restart data pipelines |

### Bucket-level (`ossify::ops::bucket`)

| Category                                          | APIs                                                                                                                                                |
| ------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `base/` | `PutBucket`, `GetBucketInfo`, `GetBucketLocation`, `GetBucketStat`, `DeleteBucket`, `ListObjectsV1` (markers), `ListObjectsV2` (continuation tokens) |
| `acl/`                                            | `PutBucketACL`, `GetBucketACL`                                                                                                                      |
| `access_monitor/`                                 | Put/Get                                                                                                                                             |
| `access_point/`                                   | CreateAccessPoint, GetAccessPoint, DeleteAccessPoint, ListAccessPoints, Put/Get/Delete AccessPointPolicy                                            |
| `object_fc_access_point/` | Object FC access points, configurations, policies, and `WriteGetObjectResponse` |
| `anti_ddos/`                                      | Init/Update/Get BucketAntiDDosInfo                                                                                                                  |
| `archive_direct_read/`                            | Put/Get                                                                                                                                             |
| `cname/` | Create/Get CNAME token, Put/List/Delete CNAME |
| `cors/` | Put/Get/Delete bucket CORS and object preflight (`OptionsObject`) |
| `data_accelerator/`                               | Put/Get/Delete                                                                                                                                      |
| `data_indexing/`                                  | Open/Get/Close/DoMetaQuery                                                                                                                          |
| `encryption/`                                     | Put/Get/Delete                                                                                                                                      |
| `https_config/`                                   | Put/Get                                                                                                                                             |
| `inventory/`                                      | Put/Get/List/Delete                                                                                                                                 |
| `lifecycle/`                                      | Put/Get/Delete                                                                                                                                      |
| `live_channel/`                                   | Put/Put-status/Get-info/Get-stat/Get-history/List/Delete LiveChannel, Post/Get VodPlaylist                                                          |
| `logging/` | Bucket logging and user-defined log fields |
| `policy/`                                         | Put/Get/Delete/GetPolicyStatus                                                                                                                      |
| `public_access_block/`                            | Put/Get/Delete (+ access-point variants)                                                                                                            |
| `qos/` + `requester_qos/`                         | Bucket-total QoS and per-requester QoS (Put/Get/List/Delete)                                                                                        |
| `redundancy_transition/`                          | Create/Get/Delete/List BucketDataRedundancyTransition                                                                                               |
| `referer/`                                        | Put/Get                                                                                                                                             |
| `replication/`                                    | Put/Get/Delete, ListReplicationLocation, ListReplicationRules, GetBucketReplicationProgress                                                         |
| `request_payment/`                                | Put/Get                                                                                                                                             |
| `resource_group/` + `resource_pool_bucket_group/` | Put/Get resource group; Put bucket→pool-group mapping                                                                                               |
| `retention/` | Initiate, complete, extend, abort or read bucket WORM; configure default object retention |
| `style/`                                          | Put/Get/List/Delete                                                                                                                                 |
| `tagging/`                                        | Put/Get/Delete                                                                                                                                      |
| `transfer_acceleration/`                          | Put/Get                                                                                                                                             |
| `versioning/` | Put/Get bucket versioning and list object versions |
| `website/`                                        | Put/Get/Delete                                                                                                                                      |
| `metadata/`, `overwrite/` | Inventory/journal metadata tables and overwrite prevention settings |

The [machine-readable OSS model](https://api.aliyun.com/meta/v1/products/Oss/versions/2019-05-17/api-docs.json) also retains nine entries marked as withdrawn. They are not part of the current resource API coverage.

### Object-level (`ossify::ops::object`)

| Category            | APIs                                                                                                                                                                                                                                                        |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `base/` | Put, get, head, copy, append, restore and delete objects; V1/V4 form signing and multipart `PostObject`; callback helpers |
| `acl/`              | PutObjectACL, GetObjectACL                                                                                                                                                                                                                                  |
| `folder/` (HNS)     | CreateDirectory, Rename, DeleteDirectory                                                                                                                                                                                                                    |
| `multipart_upload/` | InitiateMultipartUpload, UploadPart, UploadPartCopy, ListMultipartUploads, ListParts, CompleteMultipartUpload, AbortMultipartUpload                                                                                                                         |
| `select/` | SelectObject (CSV or JSON; raw bytes or decoded frames), CreateSelectCsvObjectMeta, CreateSelectJsonObjectMeta |
| `symbolic_link/`    | PutSymlink, GetSymlink                                                                                                                                                                                                                                      |
| `tagging/`          | Put/Get/Delete                                                                                                                                                                                                                                              |
| `retention/`, `legal_hold/` | Get/put version-specific object retention and legal hold |

### Vector Bucket (`ossify::ops::vector_bucket`, JSON on `oss-vectors.aliyuncs.com`)

| Category   | APIs                                                                                                    |
| ---------- | ------------------------------------------------------------------------------------------------------- |
| `bucket/`  | PutVectorBucket, GetVectorBucket, ListVectorBuckets, DeleteVectorBucket                                 |
| `index/`   | Put/Get/List/Delete vector indexes, including Fusion index creation |
| `vectors/` | Put/Get/List/Delete vectors, dense ANN search and Fusion queries |
| `policy/`, `logging/` | Get, put and delete vector bucket policy or logging |

### Tables and Agentic Buckets

- `ossify::ops::tables`: table buckets, namespaces, tables, encryption, policy,
  logging, Iceberg metadata and maintenance, and asynchronous Lance maintenance tasks.
  Configure a client for `https://{region}.oss-tables.aliyuncs.com` and pass the
  **table bucket ARN** to bucket-scoped methods. The SDK encodes an ARN as one
  path segment and signs with `osstables`. Lance maintenance requires a table
  bucket host; use the default virtual-hosted style or an already-scoped CNAME.
- `ossify::ops::agentic_bucket`: manage Agentic Buckets, spaces and their
  default attributes. This is the resource API, not the separate Agent chat,
  SSE or A2A protocols. Invitation-only MetaQuery V2 is not included.

```rust,no_run
use ossify::Client;
use ossify::ops::tables::{TableBucketOperations, TableOperations};

# async fn example() -> Result<(), ossify::Error> {
let client = Client::builder()
    .endpoint("https://cn-hangzhou.oss-tables.aliyuncs.com")
    .region("cn-hangzhou")
    .build()?;
let page = client.list_table_buckets(None).await?;
for bucket in page.table_buckets {
    let tables = client.list_tables(&bucket.arn, None).await?;
    println!("{}: {} tables on this page", bucket.name, tables.tables.len());
}
# Ok(()) }
```

## 🧭 Usage guide by feature

### Buckets and objects

```rust,no_run
use bytes::Bytes;
use ossify::Client;
use ossify::ops::bucket::base::{
    DeleteBucketOps, ListObjectsV2Ops, PutBucketConfiguration, PutBucketOps,
};
use ossify::ops::common::{DataRedundancyType, StorageClass};
use ossify::ops::object::base::{
    DeleteObjectOperations, GetObjectOperations, GetObjectOptions, GetObjectParams,
    HeadObjectOperations, PutObjectOperations, PutObjectOptions,
};

# async fn demo(client: &Client) -> Result<(), ossify::Error> {
// Create a bucket (LRS Standard)
let config = PutBucketConfiguration {
    storage_class: Some(StorageClass::Standard),
    data_redundancy_type: Some(DataRedundancyType::LocallyRedundantStorage),
};
client.put_bucket(config, None).await?;

// Upload with options
let options = PutObjectOptions::default()
    .content_type("text/plain")
    .storage_class(StorageClass::InfrequentAccess);
client
    .put_object("file.txt", Bytes::from_static(b"hello"), Some(options))
    .await?;

// Range download
let range_opts = GetObjectOptions::default().range("bytes=0-1023");
let chunk = client
    .get_object("file.txt", GetObjectParams::new(), Some(range_opts))
    .await?;

// Metadata
let meta = client.head_object("file.txt", Default::default(), None).await?;
println!("Content-Length: {:?}", meta.content_length);

// List (v2)
let page = client.list_objects_v2(None).await?;
println!("Found {} objects", page.contents.len());

// Clean up
client.delete_object("file.txt", None).await?;
client.delete_bucket().await?;
# Ok(()) }
```

### Multipart upload

```rust,no_run
use bytes::Bytes;
use ossify::Client;
use ossify::ops::object::multipart_upload::{
    CompleteMultipartUploadOperations, InitiateMultipartUploadOperations, Part, UploadPartOperations,
};

# async fn multipart(client: &Client, chunk1: Bytes, chunk2: Bytes)
#   -> Result<(), ossify::Error> {
let init = client.initiate_multipart_upload("big.bin", None).await?;
let upload_id = init.upload_id;

let p1 = client.upload_part("big.bin", &upload_id, 1, chunk1).await?;
let p2 = client.upload_part("big.bin", &upload_id, 2, chunk2).await?;

let parts = vec![Part::new(1, p1.etag), Part::new(2, p2.etag)];
client
    .complete_multipart_upload("big.bin", &upload_id, parts, None)
    .await?;
# Ok(()) }
```

### Vector Bucket (ANN search)

Vector bucket APIs live on a dedicated `{region}.oss-vectors.aliyuncs.com`
endpoint family. Set both `.bucket("examplebucket")` and `.account_id("1234567890123456")`
on a separate `Client` for bucket-scoped calls; neither is needed to list vector buckets.

```rust,no_run
use ossify::Client;
use ossify::ops::common::{VectorData, VectorDistanceMetric};
use ossify::ops::vector_bucket::{
    PutVectorBucketOps, PutVectorIndexOps, PutVectorIndexRequest, PutVectorsOps,
    PutVectorsRequest, QueryVectorsOps, QueryVectorsRequest, VectorFilter,
};
use ossify::ops::common::Vector;

# async fn vectors(client: &Client) -> Result<(), ossify::Error> {
client.put_vector_bucket(None).await?;

client
    .put_vector_index(PutVectorIndexRequest::new(
        "docs",
        1024,
        VectorDistanceMetric::Cosine,
    ))
    .await?;

client
    .put_vectors(PutVectorsRequest {
        index_name: "docs".into(),
        vectors: vec![Vector {
            key: "doc-1".into(),
            data: Some(VectorData::new(vec![0.1; 1024])),
            metadata: None,
            distance: None,
        }],
    })
    .await?;

let hits = client
    .query_vectors(
        QueryVectorsRequest::new("docs", VectorData::new(vec![0.1; 1024]), 5)
            .filter(VectorFilter::eq("lang", "en"))
            .return_distance(true),
    )
    .await?;
for hit in hits.vectors {
    println!("{} -> distance={:?}", hit.key, hit.distance);
}
# Ok(()) }
```

### SelectObject (SQL over CSV / JSON)

`SelectObject` can return raw bytes or framed data. For framed data, inspect the
terminal status: the HTTP request can succeed even if the SQL query fails.

```rust,no_run
use futures::StreamExt;
use ossify::Client;
use ossify::ops::object::select::{
    CsvInputSerialization, CsvOutputSerialization, SelectFrame, SelectObjectOps, SelectRequest,
};

# async fn run_query(client: &Client) -> Result<(), ossify::Error> {
let req = SelectRequest::new_csv(
    "select _1, _2 from ossobject where _3 > 100",
    CsvInputSerialization::default(),
    CsvOutputSerialization::default(),
)
.with_payload_crc(true);

let mut frames = client.select_object("data.csv", req).await?;

while let Some(frame) = frames.next().await {
    match frame? {
        SelectFrame::Raw(data) | SelectFrame::Data { data, .. } => print!("{}", String::from_utf8_lossy(&data)),
        SelectFrame::End { status, error_message, .. } => {
            if !(200..300).contains(&status) {
                return Err(std::io::Error::other(format!("Select failed: {status} {error_message}")).into());
            }
            break;
        }
        _ => {}
    }
}
# Ok(()) }
```

## 🔧 Configuration

### Client builder

```rust,no_run
use std::time::Duration;

use ossify::{Client, UrlStyle};

# fn demo() -> Result<(), ossify::Error> {
let client = Client::builder()
    .endpoint("https://oss-cn-hangzhou-internal.aliyuncs.com")
    .public_endpoint("https://oss-cn-hangzhou.aliyuncs.com")
    .region("cn-hangzhou")
    .bucket("my-bucket")
    .access_key_id("your-access-key-id")
    .access_key_secret("your-access-key-secret")
    .security_token("your-sts-token")           // optional
    .http_timeout(Duration::from_secs(30))
    .url_style(UrlStyle::VirtualHosted)         // VirtualHosted | Path | CName
    .build()?;
# Ok(()) }
```

Omit `.bucket(...)` for service calls. A bucket-only operation then returns
`Error::InvalidArgument` before sending a request. `list_access_points` lists
the default bucket's access points when one is set, or the account's otherwise.

URL styles:

- **VirtualHosted** (default): `https://bucket.oss-cn-hangzhou.aliyuncs.com/object`
- **Path**: `https://oss-cn-hangzhou.aliyuncs.com/bucket/object`
- **CName**: `https://custom-domain.com/object`

### Credentials

Explicit AK/SK, STS token, RRSA (ACK OIDC), or the default chain — all
via the same `Client::builder()`:

```rust,no_run
use ossify::Client;
use ossify::credentials::RrsaCredentialsProvider;

# fn demo() -> Result<(), ossify::Error> {
// ACK RRSA pod — reads ALIBABA_CLOUD_ROLE_ARN /
// ALIBABA_CLOUD_OIDC_PROVIDER_ARN / ALIBABA_CLOUD_OIDC_TOKEN_FILE.
let http = reqwest::Client::new();
let rrsa = RrsaCredentialsProvider::from_env(http).expect("RRSA env set");

let client = Client::builder()
    .endpoint("https://oss-cn-hangzhou-internal.aliyuncs.com")
    .region("cn-hangzhou")
    .bucket("my-bucket")
    .credentials_provider(rrsa)
    .build()?;
# Ok(()) }
```

If neither `access_key_id` / `access_key_secret` nor an explicit
`credentials_provider` is supplied, the builder falls back to
`DefaultCredentialsChain`, which walks:

1. `EnvironmentCredentialsProvider` — reads
   `ALIBABA_CLOUD_ACCESS_KEY_ID` / `ALIBABA_CLOUD_ACCESS_KEY_SECRET`
   (+ optional `ALIBABA_CLOUD_SECURITY_TOKEN`) or the `OSS_*` equivalents.
2. `RrsaCredentialsProvider::from_env` — RRSA/OIDC if its env vars exist.

## 🌟 Advanced features

### Presigned URLs

```rust,no_run
use ossify::{Client, QueryAuthOptions};
use ossify::ops::object::base::{GetObjectOperations, GetObjectParams};

# async fn presign(client: &Client) -> Result<(), ossify::Error> {
let opts = QueryAuthOptions::builder().x_oss_expires(3600).build();
let url = client
    .presign_get_object(
        "private-file.jpg",
        true, // public endpoint
        GetObjectParams::new(),
        None,
        opts,
    )
    .await?;
println!("presigned = {url}");
# Ok(()) }
```

If you set signed headers (such as `Content-Type` or `x-oss-*`) when presigning,
the downloader must send those headers with the same values.

### Streaming uploads

`put_object_stream` / `upload_part_stream` accept any
`futures::TryStream<Ok = bytes::Bytes>` so large files and back-pressured
producers (e.g. channels, `reqwest::Response::bytes_stream()`) can be
forwarded without buffering into memory.

### Error handling

```rust,no_run
use ossify::{Client, Error};
use ossify::ops::object::base::{GetObjectOperations, GetObjectParams};

# async fn handle(client: &Client) {
match client
    .get_object("missing.txt", GetObjectParams::new(), None)
    .await
{
    Ok(bytes) => println!("{} bytes", bytes.len()),
    Err(Error::ApiError { status_code, message }) if status_code.as_u16() == 404 => {
        println!("not found: {message:?}");
    }
    Err(e) => eprintln!("other error: {e}"),
}
# }
```

## 🏗️ Architecture

- **Resources**: `src/ops` groups operations by resource. Import the traits
  from the relevant module to expose their methods on `Client`.
- **Shared XML / JSON types** live in `src/ops/common/`.
- **Request pipeline**: classic OSS and Vectors operations declare a scope, a
  request body codec (including checksummed XML), a `Response` processor
  (`EmptyResponseProcessor` | `BodyResponseProcessor<T>` |
  `HeaderResponseProcessor<T>` | `BinaryResponseProcessor` |
  `StreamResponseProcessor`), and a `Query` type that serialises to an
  alphabetically-sorted query string.
- **Signing**: OSS V4 (`OSS4-HMAC-SHA256`) used for both request
  `Authorization` headers and presigned URLs.
- **Endpoints**: a `Client` targets one endpoint family. Use separate clients
  for classic OSS, `oss-vectors`, and `oss-tables`; the hostname alone does
  not select the correct signing resource.

### Core dependencies

- [`reqwest`](https://docs.rs/reqwest) — HTTP with selectable TLS backends and streaming.
- [`tokio`](https://docs.rs/tokio) / [`futures`](https://docs.rs/futures) — async runtime and stream primitives.
- [`serde`](https://docs.rs/serde) + [`serde_json`](https://docs.rs/serde_json) + [`quick-xml`](https://docs.rs/quick-xml) — request/response encoding.
- [`jiff`](https://docs.rs/jiff) — timestamps and durations.
- [`bytes`](https://docs.rs/bytes) — zero-copy byte buffers.
- [`hmac`](https://docs.rs/hmac) + [`sha2`](https://docs.rs/sha2) + [`sha1`](https://docs.rs/sha1) + [`crc32fast`](https://docs.rs/crc32fast) — signing and SelectObject payload CRC.

## 📖 Documentation

- [API docs on docs.rs](https://docs.rs/ossify)
- [OSS operations index](https://www.alibabacloud.com/help/en/oss/developer-reference/list-of-operations-by-function)

## 🤝 Contributing

PRs are very welcome — please open an issue first for large changes.
Every API file should include unit tests for (a) query-parameter
serialisation and (b) XML/JSON round-tripping; `cargo test --lib` +
`cargo clippy --lib --tests` must both be clean.

## 📄 License

Licensed under either of

- Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option.

---

<p align="center"><strong>Happy coding with OSS and Rust! 🦀✨</strong></p>
