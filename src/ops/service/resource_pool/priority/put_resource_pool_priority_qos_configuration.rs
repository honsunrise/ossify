//! PutResourcePoolPriorityQosConfiguration: replace the bucket/bucket-group
//! priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::{PriorityQosConfiguration, PriorityQosParams};
use crate::body::XMLBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `PutResourcePoolPriorityQosConfiguration` operation.
pub struct PutResourcePoolPriorityQosConfiguration {
    pub resource_pool: String,
    pub configuration: PriorityQosConfiguration,
}

impl Ops for PutResourcePoolPriorityQosConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<PriorityQosConfiguration>;
    type Query = PriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<PriorityQosParams, PriorityQosConfiguration>> {
        let params = PriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::PUT,
            query: Some(params),
            body: Some(self.configuration),
            ..Default::default()
        })
    }
}

pub trait PutResourcePoolPriorityQosConfigurationOps {
    /// Replace the priority QoS configuration for buckets and bucket groups
    /// in a resource pool.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolpriorityqosconfiguration>
    fn put_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
        configuration: PriorityQosConfiguration,
    ) -> impl Future<Output = Result<()>>;
}

impl PutResourcePoolPriorityQosConfigurationOps for Client {
    async fn put_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
        configuration: PriorityQosConfiguration,
    ) -> Result<()> {
        self.request(PutResourcePoolPriorityQosConfiguration {
            resource_pool: resource_pool.into(),
            configuration,
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_uses_put_and_one_query_flag() {
        let prepared = PutResourcePoolPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
            configuration: PriorityQosConfiguration::new(3, 1),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(
            crate::ser::to_string(&prepared.query.unwrap()).unwrap(),
            "priorityQos&resourcePool=hz-rp-03"
        );
        assert_eq!(prepared.body.unwrap().priority_count, 3);
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = PutResourcePoolPriorityQosConfiguration {
            resource_pool: String::new(),
            configuration: PriorityQosConfiguration::new(3, 1),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
