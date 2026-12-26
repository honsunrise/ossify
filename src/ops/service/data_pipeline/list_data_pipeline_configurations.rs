//! ListDataPipelineConfigurations.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/listdatapipelineconfigurations>

use std::future::Future;

use http::Method;
use serde::{Deserialize, Deserializer, Serialize};
use serde_with::skip_serializing_none;

use super::common::{ACTION_LIST, empty_string_as_none};
use super::configuration::DataPipelineConfiguration;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::XmlResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Query parameters for [`ListDataPipelineConfigurations`].
///
/// `prefix` and `input_bucket` are ANDed. Pagination uses `next_token`, which
/// must be sent together with the same filters; a page may be empty while
/// `next_token` is still present.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListDataPipelineConfigurationsParams {
    data_pipeline: OnlyKeyField,
    action: &'static str,
    /// Match DataPipeline names by prefix.
    pub prefix: Option<String>,
    /// Exact source bucket name (not a prefix/ARN/path).
    pub input_bucket: Option<String>,
    /// Page size in 0..=100. Omit or 0 for the default 100.
    pub max_results: Option<u32>,
    /// Token returned as `NextToken` by the previous page.
    pub next_token: Option<String>,
}

impl Default for ListDataPipelineConfigurationsParams {
    fn default() -> Self {
        Self {
            data_pipeline: OnlyKeyField,
            action: ACTION_LIST,
            prefix: None,
            input_bucket: None,
            max_results: None,
            next_token: None,
        }
    }
}

impl ListDataPipelineConfigurationsParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    pub fn input_bucket(mut self, bucket: impl Into<String>) -> Self {
        self.input_bucket = Some(bucket.into());
        self
    }

    pub fn max_results(mut self, max_results: u32) -> Self {
        self.max_results = Some(max_results);
        self
    }

    pub fn next_token(mut self, token: impl Into<String>) -> Self {
        self.next_token = Some(token.into());
        self
    }
}

fn unwrap_data_pipelines<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<DataPipelineConfiguration>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct DataPipelineConfigurations {
        #[serde(rename = "DataPipelineConfiguration", default)]
        configurations: Vec<DataPipelineConfiguration>,
    }

    Ok(Vec::<DataPipelineConfigurations>::deserialize(deserializer)?
        .into_iter()
        .flat_map(|wrapper| wrapper.configurations)
        .collect())
}

/// Response for [`ListDataPipelineConfigurations`].
///
/// The service returns full configurations (not summaries) and no total count;
/// use `next_token` to decide whether another page exists.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename = "ListDataPipelineConfigurationsResult", rename_all = "PascalCase")]
pub struct ListDataPipelineConfigurationsResult {
    #[serde(default, deserialize_with = "unwrap_data_pipelines")]
    pub data_pipeline_configurations: Vec<DataPipelineConfiguration>,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    pub next_token: Option<String>,
}

impl crate::response::XmlRoot for ListDataPipelineConfigurationsResult {
    const ROOT_TAG: &'static str = "ListDataPipelineConfigurationsResult";
}

/// The `ListDataPipelineConfigurations` operation
/// (`POST /?action=listDataPipelineConfigurations&dataPipeline&...`).
pub struct ListDataPipelineConfigurations {
    pub params: ListDataPipelineConfigurationsParams,
}

impl Ops for ListDataPipelineConfigurations {
    type Response = XmlResponseProcessor<ListDataPipelineConfigurationsResult>;
    type Body = NoneBody;
    type Query = ListDataPipelineConfigurationsParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<ListDataPipelineConfigurationsParams>> {
        if self.params.input_bucket.as_deref() == Some("") {
            return Err(crate::Error::InvalidArgument(
                "input_bucket must not be empty; omit it to list configurations for all buckets".into(),
            ));
        }
        Ok(Prepared {
            method: Method::POST,
            query: Some(self.params),
            ..Default::default()
        })
    }
}

pub trait ListDataPipelineConfigurationsOps {
    /// List the DataPipeline rules for the current account in the configured
    /// region. Filters must be repeated unchanged for continuation pages.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/listdatapipelineconfigurations>
    fn list_data_pipeline_configurations(
        &self,
        params: Option<ListDataPipelineConfigurationsParams>,
    ) -> impl Future<Output = Result<ListDataPipelineConfigurationsResult>>;
}

impl ListDataPipelineConfigurationsOps for Client {
    async fn list_data_pipeline_configurations(
        &self,
        params: Option<ListDataPipelineConfigurationsParams>,
    ) -> Result<ListDataPipelineConfigurationsResult> {
        self.request(ListDataPipelineConfigurations {
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_bucket_is_rejected() {
        let ops = ListDataPipelineConfigurations {
            params: ListDataPipelineConfigurationsParams::new().input_bucket(""),
        };
        assert!(matches!(ops.prepare(), Err(crate::Error::InvalidArgument(_))));
    }
}
