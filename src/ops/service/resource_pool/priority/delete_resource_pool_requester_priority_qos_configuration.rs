//! DeleteResourcePoolRequesterPriorityQosConfiguration: remove the
//! per-requester priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/deleteresourcepoolrequesterpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::RequesterPriorityQosParams;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DeleteResourcePoolRequesterPriorityQosConfiguration` operation.
pub struct DeleteResourcePoolRequesterPriorityQosConfiguration {
    pub resource_pool: String,
}

impl Ops for DeleteResourcePoolRequesterPriorityQosConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = RequesterPriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<RequesterPriorityQosParams>> {
        let params = RequesterPriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(params),
            ..Default::default()
        })
    }
}

pub trait DeleteResourcePoolRequesterPriorityQosConfigurationOps {
    /// Delete the requester priority QoS configuration for a resource pool.
    /// The operation takes effect immediately and cannot be undone.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/deleteresourcepoolrequesterpriorityqosconfiguration>
    fn delete_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;
}

impl DeleteResourcePoolRequesterPriorityQosConfigurationOps for Client {
    async fn delete_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
    ) -> Result<()> {
        self.request(DeleteResourcePoolRequesterPriorityQosConfiguration {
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
        let prepared = DeleteResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::DELETE);
        assert_eq!(
            crate::ser::to_string(&prepared.query.unwrap()).unwrap(),
            "requesterPriorityQos&resourcePool=hz-rp-03"
        );
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = DeleteResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
