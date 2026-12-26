//! PutResourcePoolRequesterPriorityQosConfiguration: replace the
//! per-requester priority QoS document of a resource pool.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolrequesterpriorityqosconfiguration>

use std::future::Future;

use http::Method;

use super::types::{PriorityQosConfiguration, RequesterPriorityQosParams};
use crate::body::XMLBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `PutResourcePoolRequesterPriorityQosConfiguration` operation.
pub struct PutResourcePoolRequesterPriorityQosConfiguration {
    pub resource_pool: String,
    pub configuration: PriorityQosConfiguration,
}

impl Ops for PutResourcePoolRequesterPriorityQosConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<PriorityQosConfiguration>;
    type Query = RequesterPriorityQosParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<RequesterPriorityQosParams, PriorityQosConfiguration>> {
        let params = RequesterPriorityQosParams::new(self.resource_pool);
        params.validate()?;
        Ok(Prepared {
            method: Method::PUT,
            query: Some(params),
            body: Some(self.configuration),
            ..Default::default()
        })
    }
}

pub trait PutResourcePoolRequesterPriorityQosConfigurationOps {
    /// Replace the requester priority QoS configuration for a resource pool.
    ///
    /// `Subjects` entries in `configuration` must carry requester UIDs.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolrequesterpriorityqosconfiguration>
    fn put_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
        configuration: PriorityQosConfiguration,
    ) -> impl Future<Output = Result<()>>;
}

impl PutResourcePoolRequesterPriorityQosConfigurationOps for Client {
    async fn put_resource_pool_requester_priority_qos_configuration(
        &self,
        resource_pool: impl Into<String>,
        configuration: PriorityQosConfiguration,
    ) -> Result<()> {
        self.request(PutResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: resource_pool.into(),
            configuration,
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::super::types::{PriorityLevelConfiguration, PriorityQosSubjects};
    use super::*;
    use crate::ops::common::QoSConfiguration;

    #[test]
    fn prepare_uses_requester_query_flag() {
        let prepared = PutResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: "hz-rp-03".into(),
            configuration: PriorityQosConfiguration::new(3, 1).with_priority_level(
                PriorityLevelConfiguration::new(1)
                    .with_guaranteed_qos_configuration(QoSConfiguration::bandwidth(10, -1, -1, 10, -1, -1))
                    .with_subjects(PriorityQosSubjects::new().with_requester("1111111111111111")),
            ),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(
            crate::ser::to_string(&prepared.query.unwrap()).unwrap(),
            "requesterPriorityQos&resourcePool=hz-rp-03"
        );
    }

    #[test]
    fn prepare_rejects_empty_resource_pool() {
        let err = PutResourcePoolRequesterPriorityQosConfiguration {
            resource_pool: String::new(),
            configuration: PriorityQosConfiguration::new(3, 1),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
