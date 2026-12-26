//! DeleteResourcePoolPriorityQosConfiguration: remove the bucket/bucket-group
//! priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/deleteresourcepoolpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::PriorityQosParams;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DeleteResourcePoolPriorityQosConfiguration` operation.
pub struct DeleteResourcePoolPriorityQosConfiguration {
    pub resource_pool: String,
}

impl Ops for DeleteResourcePoolPriorityQosConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = PriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<PriorityQosParams>> {
        let params = PriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(params),
            ..Default::default()
        })
    }
}

pub trait DeleteResourcePoolPriorityQosConfigurationOps {
    /// Delete the priority QoS configuration for buckets and bucket groups in
    /// a resource pool. The operation takes effect immediately and cannot be
    /// undone.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/deleteresourcepoolpriorityqosconfiguration>
    fn delete_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;
}

impl DeleteResourcePoolPriorityQosConfigurationOps for Client {
    async fn delete_resource_pool_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> Result<()> {
        self.request(DeleteResourcePoolPriorityQosConfiguration {
            resource_pool: resource_pool.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_uses_delete() {
        let prepared = DeleteResourcePoolPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::DELETE);
        assert_eq!(
            crate::ser::to_string(&prepared.query.unwrap()).unwrap(),
            "priorityQos&resourcePool=hz-rp-03"
        );
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = DeleteResourcePoolPriorityQosConfiguration {
            resource_pool: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
