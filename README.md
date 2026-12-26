<div align="center">

<img src="https://raw.githubusercontent.com/honsunrise/ossify/main/assets/banner.jpg" alt="Ossify — Alibaba Cloud OSS SDK for Rust" width="100%" />

<p>
  <a href="https://crates.io/crates/ossify"><img src="https://img.shields.io/crates/v/ossify?style=flat-square&logo=rust&color=orange" alt="Crates.io" /></a>
  <a href="https://docs.rs/ossify"><img src="https://img.shields.io/docsrs/ossify?style=flat-square&logo=docs.rs" alt="Documentation" /></a>
  <a href="https://github.com/honsunrise/ossify/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/honsunrise/ossify/ci.yml?branch=main&style=flat-square&logo=github" alt="CI" /></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/MSRV-1.88%2B-blue?style=flat-square&logo=rust" alt="MSRV 1.88+" /></a>
  <a href="LICENSE-APACHE"><img src="https://img.shields.io/crates/l/ossify?style=flat-square" alt="License" /></a>
</p>

[Quick Start](#quick-start) ·
[Highlights](#highlights) ·
[Endpoint Families](#endpoint-families) ·
[API Coverage](#api-coverage) ·
[Usage Guide](#usage-guide) ·
[Configuration](#configuration) ·
[Architecture](#architecture)

</div>

---

**Ossify** is an asynchronous Rust SDK for Alibaba Cloud Object Storage Service (OSS). Built on `reqwest` 0.13 and Rust 2024 (`MSRV 1.88`), it provides strongly typed resource APIs, back-pressured streaming transfers, and full OSS V4 request and presigned URL signing across classic OSS, Vector Buckets, OSS Tables, Agentic Buckets, and VibeFlow data pipelines.

## Highlights

| Capability | Details |
| :--- | :--- |
| **Full-Spectrum Resource APIs** | Classic [OSS operations](https://www.alibabacloud.com/help/en/oss/developer-reference/list-of-operations-by-function), [Vector Buckets](https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/) & Fusion search, [OSS Tables](https://help.aliyun.com/zh/oss/developer-reference/tablebucket-api) (Iceberg & Lance), [Agentic Buckets](https://help.aliyun.com/zh/oss/developer-reference/apis-for-oss-agentic-bucket), and [AI VibeFlow data pipelines](https://help.aliyun.com/zh/oss/developer-reference/data-pipeline-api). |
| **Async & Streaming Native** | Powered by `reqwest` 0.13, `tokio`, and `bytes`, with full `futures::TryStream` support for zero-buffering uploads and downloads. |
| **OSS V4 Signing & Credentials** | `OSS4-HMAC-SHA256` signing for headers and presigned URLs, with a default credentials chain covering explicit AK/SK, STS, environment variables, and ACK RRSA/OIDC. |
| **Strict Protocol & Wire Safety** | Typed XML/JSON codecs with root-tag and namespace checks, media-type validation, error-envelope detection on 2xx responses, safe key/query escaping, and SelectObject payload CRC verification. |
| **Modular Trait Surface** | Operations are grouped under `ossify::ops::*`; import only the traits for the resources you use to attach methods directly onto `Client`. |
| **Selectable TLS Backends** | Mirrors `reqwest`'s TLS features (`default-tls`, `rustls`, `rustls-no-provider`, `native-tls`, and vendored/no-ALPN variants). |

## Quick Start

Add `ossify` to your `Cargo.toml`:

```toml
[dependencies]
ossify = "0.5"
tokio = { version = "1", features = ["full"] }
bytes = "1"
```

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

    // Upload an object
    let put = client
        .put_object("hello.txt", Bytes::from_static(b"Hello, OSS!"), None)
        .await?;
    println!("ETag = {}", put.etag);

    // Download the object
    let body = client
        .get_object("hello.txt", GetObjectParams::new(), None)
        .await?;
    println!("{}", String::from_utf8_lossy(&body));

    Ok(())
}
```

### TLS Features

`ossify` mirrors `reqwest`'s TLS feature names so you can choose your TLS stack without extra glue:

| Feature | TLS Backend | Notes |
| :--- | :--- | :--- |
| `default-tls` *(default)* | `reqwest/default-tls` | Enabled out of the box |
| `rustls` | `reqwest/rustls` | Pure-Rust TLS with an included crypto provider |
| `rustls-no-provider` | `reqwest/rustls-no-provider` | Bring your own `rustls` crypto provider |
| `native-tls` | `reqwest/native-tls` | Platform-native TLS (`Secure Transport` / `SChannel` / `OpenSSL`) |
| `native-tls-vendored` | `reqwest/native-tls-vendored` | Statically linked vendored OpenSSL |
| `native-tls-no-alpn` | `reqwest/native-tls-no-alpn` | Native TLS without ALPN |
| `native-tls-vendored-no-alpn` | `reqwest/native-tls-vendored-no-alpn` | Vendored native TLS without ALPN |

```toml
# Default: enables reqwest's default-tls backend
ossify = "0.5"

# Rustls with an included crypto provider
ossify = { version = "0.5", default-features = false, features = ["rustls"] }

# Rustls with a caller-supplied crypto provider
ossify = { version = "0.5", default-features = false, features = ["rustls-no-provider"] }

# Platform-native TLS
ossify = { version = "0.5", default-features = false, features = ["native-tls"] }
```

## Endpoint Families

A `Client` targets a single endpoint family; create separate clients when calling across classic OSS, Vector Buckets, and OSS Tables.

| Family | Module | Regional Endpoint Pattern | Client Requirements | Wire & Signing |
| :--- | :--- | :--- | :--- | :--- |
| **Classic OSS** | `ossify::ops::{service, bucket, object}` | `https://oss-{region}.aliyuncs.com` | Omit `.bucket(...)` for service-level calls; set `.bucket(...)` for bucket/object calls | XML & binary · `oss` |
| **Vector Buckets** | `ossify::ops::vector_bucket` | `https://{region}.oss-vectors.aliyuncs.com` | Set `.bucket(...)` and `.account_id(...)` for bucket calls; omit both for `list_vector_buckets` | JSON · `acs:ossvector:...` |
| **OSS Tables** | `ossify::ops::tables` | `https://{region}.oss-tables.aliyuncs.com` | Pass the **table bucket ARN** to bucket/namespace/table calls; Lance tasks require virtual-hosted or bucket-scoped CNAME | JSON · `osstables` |
| **Agentic Buckets** | `ossify::ops::agentic_bucket` | `https://oss-{region}.aliyuncs.com` | Resource management API (buckets, spaces, attribute templates); excludes Agent chat/SSE/A2A protocols | XML & JSON · `oss` |

## API Coverage

| Scope | Module | Highlights |
| :--- | :--- | :--- |
| **Service** | `ossify::ops::service` | Regions, bucket listing, Anti-DDoS, PublicAccessBlock, redundancy transitions, Resource Pool & priority QoS, Batch jobs, VibeFlow data pipelines |
| **Bucket** | `ossify::ops::bucket` | Lifecycle, versioning, encryption, replication, WORM retention, CORS, policies, logging, access points, Object FC, CNAME, indexing, styles, metadata & overwrite settings |
| **Object** | `ossify::ops::object` | Put/Get/Head/Copy/Append/Restore/Delete, streaming & multipart uploads, V1/V4 form `PostObject`, HNS folders, SelectObject, symlinks, tags, per-version retention & legal hold |
| **Vector Bucket** | `ossify::ops::vector_bucket` | Vector buckets, ANN & Fusion indexes, vector CRUD, dense ANN & Fusion queries, bucket policy & logging |
| **Tables** | `ossify::ops::tables` | Table buckets, namespaces, tables, encryption, policy, logging, Iceberg metadata & maintenance, asynchronous Lance maintenance tasks |
| **Agentic Bucket** | `ossify::ops::agentic_bucket` | Agentic Buckets, spaces, and default attribute management |

> **Note:** The [machine-readable OSS model](https://api.aliyun.com/meta/v1/products/Oss/versions/2019-05-17/api-docs.json) also retains nine withdrawn entries, and invitation-only MetaQuery V2 is excluded; neither is part of the resource API surface.

<details>
<summary><strong>Service-level operations (<code>ossify::ops::service</code>)</strong></summary>

| Group | APIs |
| :--- | :--- |
| Regions & buckets | `DescribeRegions`, `ListBuckets` |
| User-level Anti-DDoS | `InitUserAntiDDosInfo`, `UpdateUserAntiDDosInfo`, `GetUserAntiDDosInfo` |
| User-level PublicAccessBlock | `PutPublicAccessBlock`, `GetPublicAccessBlock`, `DeletePublicAccessBlock` |
| Data redundancy | `ListUserDataRedundancyTransition` |
| Resource Pool (`resource_pool/`) | Pool and bucket-group listing, requester and group QoS, pool/requester priority QoS |
| Batch jobs (`batch/`) | Create, describe, and list jobs; update job priority or status |
| VibeFlow (`data_pipeline/`) | Put, get, list, delete, pause, and restart data pipelines |

</details>

<details>
<summary><strong>Bucket-level operations (<code>ossify::ops::bucket</code>)</strong></summary>

| Category | APIs |
| :--- | :--- |
| `base/` | `PutBucket`, `GetBucketInfo`, `GetBucketLocation`, `GetBucketStat`, `DeleteBucket`, `ListObjectsV1` (markers), `ListObjectsV2` (continuation tokens) |
| `acl/` | `PutBucketACL`, `GetBucketACL` |
| `access_monitor/` | Put / Get |
| `access_point/` | `CreateAccessPoint`, `GetAccessPoint`, `DeleteAccessPoint`, `ListAccessPoints`, Put/Get/Delete AccessPointPolicy |
| `object_fc_access_point/` | Object FC access points, configurations, policies, and `WriteGetObjectResponse` |
| `anti_ddos/` | Init / Update / Get `BucketAntiDDosInfo` |
| `archive_direct_read/` | Put / Get |
| `cname/` | Create/Get CNAME token; Put/List/Delete CNAME |
| `cors/` | Put/Get/Delete bucket CORS and object preflight (`OptionsObject`) |
| `data_accelerator/` | Put / Get / Delete |
| `data_indexing/` | Open / Get / Close / `DoMetaQuery` |
| `encryption/` | Put / Get / Delete |
| `https_config/` | Put / Get |
| `inventory/` | Put / Get / List / Delete |
| `lifecycle/` | Put / Get / Delete |
| `live_channel/` | Put, Put-status, Get-info, Get-stat, Get-history, List, Delete `LiveChannel`; Post/Get `VodPlaylist` |
| `logging/` | Bucket logging and user-defined log fields |
| `policy/` | Put / Get / Delete / `GetPolicyStatus` |
| `public_access_block/` | Put / Get / Delete (+ access-point variants) |
| `qos/` + `requester_qos/` | Bucket-total QoS and per-requester QoS (Put / Get / List / Delete) |
| `redundancy_transition/` | Create / Get / Delete / List `BucketDataRedundancyTransition` |
| `referer/` | Put / Get |
| `replication/` | Put / Get / Delete, `ListReplicationLocation`, `ListReplicationRules`, `GetBucketReplicationProgress` |
| `request_payment/` | Put / Get |
| `resource_group/` + `resource_pool_bucket_group/` | Put/Get resource group; Put bucket-to-pool-group mapping |
| `retention/` | Initiate, complete, extend, abort, or read bucket WORM; configure default object retention |
| `style/` | Put / Get / List / Delete |
| `tagging/` | Put / Get / Delete |
| `transfer_acceleration/` | Put / Get |
| `versioning/` | Put/Get bucket versioning and list object versions |
| `website/` | Put / Get / Delete |
| `metadata/`, `overwrite/` | Inventory/journal metadata tables and overwrite prevention settings |

</details>

<details>
<summary><strong>Object-level operations (<code>ossify::ops::object</code>)</strong></summary>

| Category | APIs |
| :--- | :--- |
| `base/` | Put, get, head, copy, append, restore, and delete objects; V1/V4 form signing and multipart `PostObject`; callback helpers |
| `acl/` | `PutObjectACL`, `GetObjectACL` |
| `folder/` (HNS) | `CreateDirectory`, `Rename`, `DeleteDirectory` |
| `multipart_upload/` | `InitiateMultipartUpload`, `UploadPart`, `UploadPartCopy`, `ListMultipartUploads`, `ListParts`, `CompleteMultipartUpload`, `AbortMultipartUpload` |
| `select/` | `SelectObject` (CSV or JSON; raw bytes or decoded frames), `CreateSelectCsvObjectMeta`, `CreateSelectJsonObjectMeta` |
| `symbolic_link/` | `PutSymlink`, `GetSymlink` |
| `tagging/` | Put / Get / Delete |
| `retention/`, `legal_hold/` | Get/Put version-specific object retention and legal hold |

</details>

<details>
<summary><strong>Vector Bucket, Tables, and Agentic Bucket operations</strong></summary>

| Module | Category | APIs |
| :--- | :--- | :--- |
| `ossify::ops::vector_bucket` | `bucket/` | `PutVectorBucket`, `GetVectorBucket`, `ListVectorBuckets`, `DeleteVectorBucket` |
| `ossify::ops::vector_bucket` | `index/` | Put/Get/List/Delete vector indexes, including Fusion index creation |
| `ossify::ops::vector_bucket` | `vectors/` | Put/Get/List/Delete vectors, dense ANN search, and Fusion queries |
| `ossify::ops::vector_bucket` | `policy/`, `logging/` | Get, put, and delete vector bucket policy or logging |
| `ossify::ops::tables` | `bucket`, `namespace`, `table`, `maintenance`, `lance` | Table buckets, namespaces, tables, encryption, policy, logging, Iceberg metadata & maintenance, asynchronous Lance tasks |
| `ossify::ops::agentic_bucket` | `bucket`, `acl`, `encryption`, `policy`, `public_access_block`, `versioning` | Agentic Buckets, spaces, and default attribute management |

</details>

## Usage Guide

### Buckets and Objects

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

### Multipart and Streaming Uploads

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

For large payloads or back-pressured producers (such as channels or `reqwest::Response::bytes_stream()`), `put_object_stream` and `upload_part_stream` accept any `futures::TryStream<Ok = bytes::Bytes>` without buffering the body into memory.

### Vector Buckets (ANN Search)

Configure a dedicated `Client` for `https://{region}.oss-vectors.aliyuncs.com` with both `.bucket(...)` and `.account_id(...)` for bucket-scoped calls (omit both to call `list_vector_buckets`):

```rust,no_run
use ossify::Client;
use ossify::ops::common::{Vector, VectorData, VectorDistanceMetric};
use ossify::ops::vector_bucket::{
    PutVectorBucketOps, PutVectorIndexOps, PutVectorIndexRequest, PutVectorsOps,
    PutVectorsRequest, QueryVectorsOps, QueryVectorsRequest, VectorFilter,
};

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

### OSS Tables

Configure a `Client` for `https://{region}.oss-tables.aliyuncs.com` and pass the **table bucket ARN** to bucket-scoped methods. Ossify encodes the ARN as a single path segment and signs with `osstables`.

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

### SelectObject (SQL over CSV / JSON)

`SelectObject` streams either raw bytes or framed records. For framed streams, always inspect `SelectFrame::End`: the HTTP status can be `200 OK` even when the SQL evaluation fails mid-stream.

```rust,no_run
use std::io::Write;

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
        SelectFrame::Raw(data) | SelectFrame::Data { data, .. } => {
            std::io::stdout().write_all(&data)?;
        }
        SelectFrame::End { status, error_message, .. } => {
            if !(200..300).contains(&status) {
                return Err(std::io::Error::other(format!(
                    "Select failed: {status} {error_message}"
                ))
                .into());
            }
            break;
        }
        _ => {}
    }
}
# Ok(()) }
```

### Presigned URLs

```rust,no_run
use ossify::{Client, QueryAuthOptions};
use ossify::ops::object::base::{GetObjectOperations, GetObjectParams};

# async fn presign(client: &Client) -> Result<(), ossify::Error> {
let opts = QueryAuthOptions::builder().x_oss_expires(3600).build();
let url = client
    .presign_get_object(
        "private-file.jpg",
        true, // use public endpoint
        GetObjectParams::new(),
        None,
        opts,
    )
    .await?;
println!("presigned = {url}");
# Ok(()) }
```

> **Note:** Any signed headers included when presigning (such as `Content-Type` or `x-oss-*`) must be sent with identical values by the HTTP client consuming the URL.

### Error Handling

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

## Configuration

### Client Builder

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

Omit `.bucket(...)` for service-level calls; invoking a bucket-only operation then returns `Error::InvalidArgument` before sending any request. `list_access_points` lists the configured bucket's access points when a bucket is set, or the account's access points otherwise.

| `UrlStyle` | Example Request URL |
| :--- | :--- |
| `UrlStyle::VirtualHosted` *(default)* | `https://bucket.oss-cn-hangzhou.aliyuncs.com/object` |
| `UrlStyle::Path` | `https://oss-cn-hangzhou.aliyuncs.com/bucket/object` |
| `UrlStyle::CName` | `https://custom-domain.com/object` |

### Credentials

Configure explicit AK/SK, STS tokens, ACK RRSA/OIDC, or rely on `DefaultCredentialsChain` via the same `Client::builder()`:

| Priority | Provider | Environment Variables |
| :--- | :--- | :--- |
| 1 | Explicit `.access_key_id(...)` / `.access_key_secret(...)` or `.credentials_provider(...)` | — |
| 2 | `EnvironmentCredentialsProvider` | `ALIBABA_CLOUD_ACCESS_KEY_ID` / `ALIBABA_CLOUD_ACCESS_KEY_SECRET` (+ optional `ALIBABA_CLOUD_SECURITY_TOKEN`), or `OSS_*` equivalents |
| 3 | `RrsaCredentialsProvider::from_env` | `ALIBABA_CLOUD_ROLE_ARN`, `ALIBABA_CLOUD_OIDC_PROVIDER_ARN`, `ALIBABA_CLOUD_OIDC_TOKEN_FILE` |

```rust,no_run
use ossify::Client;
use ossify::credentials::RrsaCredentialsProvider;

# fn demo() -> Result<(), ossify::Error> {
// ACK RRSA pod — reads ALIBABA_CLOUD_ROLE_ARN,
// ALIBABA_CLOUD_OIDC_PROVIDER_ARN, and ALIBABA_CLOUD_OIDC_TOKEN_FILE.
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

## Architecture

```text
Client::method(...)
  └─▶ Ops::prepare()           # Method, key escaping, headers, sorted query, XML/JSON/stream body
        └─▶ Endpoint resolver  # VirtualHosted | Path | CName + scope/ARN canonicalization
              └─▶ OSS V4 sign  # OSS4-HMAC-SHA256 (Authorization header or presigned query)
                    └─▶ reqwest HTTP transport (redirects disabled for signed OSS calls)
                          └─▶ ResponseProcessor  # Strict XML / JSON / Header / Binary / Stream decoding
```

- **Resource Modules (`src/ops/`)**: Operations are organized by resource; shared XML/JSON models live in `src/ops/common/`.
- **Request Encoding**: Object keys and query parameters are escaped on the wire; `SelectRequest` constructors base64-encode SQL and `b64_delimiter` encodes custom delimiters.
- **Response Processors (`src/response.rs`)**:
  - `EmptyResponseProcessor` and `EmptyHeaderResponseProcessor<T>`
  - `HeaderResponseProcessor<T>`
  - `XmlResponseProcessor<T>`, `JsonResponseProcessor<T>`, and `BodyResponseProcessor<T>`
  - `BinaryResponseProcessor` and `StreamResponseProcessor`

### Core Dependencies

| Crate | Role |
| :--- | :--- |
| [`reqwest`](https://docs.rs/reqwest) | Async HTTP client with selectable TLS backends and streaming |
| [`tokio`](https://docs.rs/tokio) / [`futures`](https://docs.rs/futures) | Async runtime and stream abstractions |
| [`serde`](https://docs.rs/serde) / [`serde_json`](https://docs.rs/serde_json) / [`quick-xml`](https://docs.rs/quick-xml) | Typed XML and JSON serialization/deserialization |
| [`jiff`](https://docs.rs/jiff) | Timestamps and durations |
| [`bytes`](https://docs.rs/bytes) | Zero-copy byte buffers |
| [`hmac`](https://docs.rs/hmac) / [`sha2`](https://docs.rs/sha2) / [`sha1`](https://docs.rs/sha1) / [`crc32fast`](https://docs.rs/crc32fast) | V4/V1 signing and SelectObject payload CRC |

## Documentation & Contributing

- **API Reference**: [docs.rs/ossify](https://docs.rs/ossify)
- **Alibaba Cloud OSS Reference**: [List of Operations by Function](https://www.alibabacloud.com/help/en/oss/developer-reference/list-of-operations-by-function)
- **Release Notes**: [CHANGELOG.md](CHANGELOG.md)

Pull requests are welcome—please open an issue first for large changes. Every new operation should include unit tests covering query-parameter serialization and XML/JSON round-tripping, and pass:

```bash
taplo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option.

---

<p align="center">Built with Rust for Alibaba Cloud OSS</p>
