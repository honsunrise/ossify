//! DeleteBucketOverwriteConfig: delete the bucket's overwrite-protection
//! rules.
//!
//! `DELETE /?overwriteConfig`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/deletebucketoverwriteconfig>

use std::future::Future;

use http::Method;

use super::OverwriteConfigParams;
use super::types::bodyless_headers;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `DeleteBucketOverwriteConfig` operation.
pub struct DeleteBucketOverwriteConfig;

impl Ops for DeleteBucketOverwriteConfig {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = OverwriteConfigParams;

    fn prepare(self) -> Result<Prepared<OverwriteConfigParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(OverwriteConfigParams::default()),
            headers: Some(bodyless_headers()?),
            ..Default::default()
        })
    }
}

/// Trait for `DeleteBucketOverwriteConfig`.
pub trait DeleteBucketOverwriteConfigOps {
    /// Delete all overwrite-protection rules from the bucket.
    ///
    /// The service returns `204 No Content` on success.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/deletebucketoverwriteconfig>
    fn delete_bucket_overwrite_config(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteBucketOverwriteConfigOps for Client {
    async fn delete_bucket_overwrite_config(&self) -> Result<()> {
        self.request(DeleteBucketOverwriteConfig).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_sends_empty_body_checksum() {
        let prepared = DeleteBucketOverwriteConfig.prepare().unwrap();
        assert_eq!(prepared.method, Method::DELETE);
        assert_eq!(
            prepared.headers.as_ref().unwrap().get("content-md5").unwrap(),
            "1B2M2Y8AsgTpgAmY7PhCfg=="
        );
    }
}
