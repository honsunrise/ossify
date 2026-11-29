//! GetBucketOverwriteConfig: query the bucket's overwrite-protection rules.
//!
//! `GET /?overwriteConfig`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/getbucketoverwriteconfig>

use std::future::Future;

use http::Method;

use super::types::bodyless_headers;
use super::{OverwriteConfigParams, OverwriteConfiguration};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::BodyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `GetBucketOverwriteConfig` operation.
pub struct GetBucketOverwriteConfig;

impl Ops for GetBucketOverwriteConfig {
    type Response = BodyResponseProcessor<OverwriteConfiguration>;
    type Body = NoneBody;
    type Query = OverwriteConfigParams;

    fn prepare(self) -> Result<Prepared<OverwriteConfigParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(OverwriteConfigParams::default()),
            headers: Some(bodyless_headers()?),
            ..Default::default()
        })
    }
}

/// Trait for `GetBucketOverwriteConfig`.
pub trait GetBucketOverwriteConfigOps {
    /// Retrieve the bucket's overwrite-protection rules.
    ///
    /// A `404 NoSuchOverwriteConfiguration` API error means the bucket has no
    /// overwrite configuration.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/getbucketoverwriteconfig>
    fn get_bucket_overwrite_config(&self) -> impl Future<Output = Result<OverwriteConfiguration>>;
}

impl GetBucketOverwriteConfigOps for Client {
    async fn get_bucket_overwrite_config(&self) -> Result<OverwriteConfiguration> {
        self.request(GetBucketOverwriteConfig).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_sends_empty_body_checksum() {
        let prepared = GetBucketOverwriteConfig.prepare().unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.body.is_none());
        assert_eq!(
            prepared.headers.as_ref().unwrap().get("content-md5").unwrap(),
            "1B2M2Y8AsgTpgAmY7PhCfg=="
        );
    }
}
