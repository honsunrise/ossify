//! GetResourcePoolRequesterPriorityQosConfiguration: fetch the
//! per-requester priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getresourcepoolrequesterpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::{PriorityQosConfiguration, RequesterPriorityQosParams};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `GetResourcePoolRequesterPriorityQosConfiguration` operation.
pub struct GetResourcePoolRequesterPriorityQosConfiguration {
    pub resource_pool: String,
}

impl Ops for GetResourcePoolRequesterPriorityQosConfiguration {
    type Response = XmlResponseProcessor<PriorityQosConfiguration>;
    type Body = NoneBody;
    type Query = RequesterPriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<RequesterPriorityQosParams>> {
        let params = RequesterPriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::GET,
            query: Some(params),
            ..Default::default()
        })
    }
}

pub trait GetResourcePoolRequesterPriorityQosConfigurationOps {
    /// Fetch the requester priority QoS configuration for a resource pool.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getresourcepoolrequesterpriorityqosconfiguration>
    fn get_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> impl Future<Output = Result<PriorityQosConfiguration>>;
}

impl GetResourcePoolRequesterPriorityQosConfigurationOps for Client {
    async fn get_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> Result<PriorityQosConfiguration> {
        self.request(GetResourcePoolRequesterPriorityQosConfiguration {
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
        let prepared = GetResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.body.is_none());
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = GetResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
