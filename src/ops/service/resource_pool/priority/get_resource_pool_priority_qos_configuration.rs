//! GetResourcePoolPriorityQosConfiguration: fetch the bucket/bucket-group
//! priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getresourcepoolpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::{PriorityQosConfiguration, PriorityQosParams};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `GetResourcePoolPriorityQosConfiguration` operation.
pub struct GetResourcePoolPriorityQosConfiguration {
    pub resource_pool: String,
}

impl Ops for GetResourcePoolPriorityQosConfiguration {
    type Response = XmlResponseProcessor<PriorityQosConfiguration>;
    type Body = NoneBody;
    type Query = PriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<PriorityQosParams>> {
        let params = PriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::GET,
            query: Some(params),
            ..Default::default()
        })
    }
}

pub trait GetResourcePoolPriorityQosConfigurationOps {
    /// Fetch the priority QoS configuration for buckets and bucket groups in
    /// a resource pool.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getresourcepoolpriorityqosconfiguration>
    fn get_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> impl Future<Output = Result<PriorityQosConfiguration>>;
}

impl GetResourcePoolPriorityQosConfigurationOps for Client {
    async fn get_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> Result<PriorityQosConfiguration> {
        self.request(GetResourcePoolPriorityQosConfiguration {
            resource_pool: resource_pool.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_uses_get() {
        let prepared = GetResourcePoolPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.body.is_none());
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = GetResourcePoolPriorityQosConfiguration {
            resource_pool: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
