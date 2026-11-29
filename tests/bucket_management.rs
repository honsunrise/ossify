//! Wire-format regressions for bucket metadata management, overwrite
//! protection, and batch-operation jobs.
//!
//! The tests drive a real `Client` request against a loopback server so the
//! assertions cover the request line (including service-vs-bucket addressing),
//! signed-query order and percent-encoding, XML bodies, `Content-MD5`
//! behavior, and response decoding.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, ensure};
use ossify::ops::bucket::metadata::{
    CreateBucketMetadataConfigurationOps,
    GetBucketMetadataConfigurationOps,
    InventoryTableConfiguration,
    JournalTableConfiguration,
    MetadataConfiguration,
    MetadataConfigurationOptions,
    MetadataTableRecordExpiration,
};
use ossify::ops::bucket::overwrite::{
    GetBucketOverwriteConfigOps,
    OverwriteConfiguration,
    OverwritePrincipals,
    OverwriteRule,
    PutBucketOverwriteConfigOps,
};
use ossify::ops::service::batch::{
    AddObjectTagging,
    BatchJobManifest,
    BatchJobManifestLocation,
    BatchJobManifestSpec,
    BatchJobReport,
    BatchOperation,
    CreateJobOps,
    CreateJobRequest,
    DescribeJobOps,
    ListJobsOps,
    ListJobsParams,
    RequestedJobStatus,
    UpdateJobPriorityOps,
    UpdateJobStatusOps,
};
use ossify::{Client, UrlStyle};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

struct CapturedRequest {
    request_line: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn capture_request(listener: TcpListener, response: &[u8]) -> Result<CapturedRequest> {
    let (stream, _) = listener.accept().await?;
    let mut reader = BufReader::new(stream);

    let mut request_line = String::new();
    ensure!(reader.read_line(&mut request_line).await? != 0, "missing request line");

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        ensure!(reader.read_line(&mut line).await? != 0, "incomplete headers");
        if line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').expect("malformed header");
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    let content_length: usize = headers
        .get("content-length")
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or(0);
    let mut body = vec![0; content_length];
    reader.read_exact(&mut body).await?;

    reader.get_mut().write_all(response).await?;
    Ok(CapturedRequest {
        request_line: request_line.trim_end().to_string(),
        headers,
        body,
    })
}

fn test_client(endpoint: &str, bucket: Option<&str>) -> Result<Client> {
    let mut builder = Client::builder()
        .endpoint(endpoint)
        .region("cn-hangzhou")
        .url_style(UrlStyle::Path)
        .http_timeout(Duration::from_secs(5))
        .access_key_id("test-ak")
        .access_key_secret("test-sk");
    if let Some(bucket) = bucket {
        builder = builder.bucket(bucket);
    }
    Ok(builder.build()?)
}

fn header<'a>(request: &'a CapturedRequest, name: &str) -> &'a str {
    request
        .headers
        .get(name)
        .unwrap_or_else(|| panic!("missing header {name} in {:?}", request.headers))
}

fn xml_response(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

const EMPTY_OK: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

fn metadata_configuration() -> MetadataConfiguration {
    MetadataConfiguration::new(JournalTableConfiguration::new(MetadataTableRecordExpiration::enabled(7)))
        .inventory_table_configuration(InventoryTableConfiguration::enabled())
}

fn overwrite_configuration() -> OverwriteConfiguration {
    OverwriteConfiguration::new(vec![
        OverwriteRule::forbid()
            .id("rule-001")
            .prefix("a/")
            .suffix(".txt")
            .principals(OverwritePrincipals::new(["1234567890123456"])),
        OverwriteRule::forbid().id("rule-002").prefix("images/"),
    ])
}

#[tokio::test]
async fn create_bucket_metadata_configuration_wire_format() -> Result<()> {
    const EXPECTED_BODY: &str = "<MetadataConfiguration><JournalTableConfiguration><RecordExpiration><Expiration>ENABLED</Expiration><Days>7</Days></RecordExpiration></JournalTableConfiguration><InventoryTableConfiguration><ConfigurationState>ENABLED</ConfigurationState></InventoryTableConfiguration></MetadataConfiguration>";

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), Some("examplebucket"))?;

    let exchange = async {
        let request = client.create_bucket_metadata_configuration(
            metadata_configuration(),
            Some(MetadataConfigurationOptions::default().expected_bucket_owner("1234567890123456")),
        );
        let (captured, result) = tokio::join!(capture_request(listener, EMPTY_OK), request);
        result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>(captured)
    };
    let captured = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "POST /examplebucket/?metadataConfiguration HTTP/1.1");
    assert_eq!(header(&captured, "content-type"), "application/xml");
    assert_eq!(header(&captured, "content-md5"), "j43gvrkbjye5H7CEeZcisw==");
    assert_eq!(header(&captured, "x-oss-expected-bucket-owner"), "1234567890123456");
    assert!(header(&captured, "authorization").starts_with("OSS4-HMAC-SHA256 Credential=test-ak/"));
    assert_eq!(captured.body.as_slice(), EXPECTED_BODY.as_bytes());
    Ok(())
}

#[tokio::test]
async fn get_bucket_metadata_configuration_decodes_response_and_checksums_empty_body() -> Result<()> {
    let response_body = r#"<GetBucketMetadataConfigurationResult>
  <MetadataConfigurationResult>
    <DestinationResult>
      <TableBucketArn>acs:oss:cn-hangzhou:1234567890123456:table-bucket/oss-managed-table-bucket</TableBucketArn>
      <TableBucketType>oss-managed</TableBucketType>
      <TableNamespace>b_examplebucket</TableNamespace>
    </DestinationResult>
    <JournalTableConfigurationResult>
      <TableStatus>ACTIVE</TableStatus>
      <TableName>journal</TableName>
      <TableArn>acs:oss:cn-hangzhou:1234567890123456:table/b_examplebucket/journal</TableArn>
      <RecordExpiration><Expiration>ENABLED</Expiration><Days>7</Days></RecordExpiration>
    </JournalTableConfigurationResult>
    <InventoryTableConfigurationResult>
      <ConfigurationState>ENABLED</ConfigurationState>
      <TableStatus>BACKFILLING</TableStatus>
      <TableName>inventory</TableName>
      <TableArn>acs:oss:cn-hangzhou:1234567890123456:table/b_examplebucket/inventory</TableArn>
    </InventoryTableConfigurationResult>
  </MetadataConfigurationResult>
</GetBucketMetadataConfigurationResult>"#;
    let response = xml_response(response_body);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), Some("examplebucket"))?;

    let exchange = async {
        let request = client.get_bucket_metadata_configuration(None);
        let (captured, result) = tokio::join!(capture_request(listener, &response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "GET /examplebucket/?metadataConfiguration HTTP/1.1");
    assert_eq!(header(&captured, "content-md5"), "1B2M2Y8AsgTpgAmY7PhCfg==");
    let configuration = result.metadata_configuration_result;
    assert_eq!(
        configuration
            .destination_result
            .unwrap()
            .table_namespace
            .as_deref(),
        Some("b_examplebucket")
    );
    let journal = configuration.journal_table_configuration_result.unwrap();
    assert_eq!(journal.table_status.as_deref(), Some("ACTIVE"));
    assert_eq!(journal.record_expiration.unwrap().days, Some(7));
    let inventory = configuration.inventory_table_configuration_result.unwrap();
    assert_eq!(inventory.table_status.as_deref(), Some("BACKFILLING"));
    Ok(())
}

#[tokio::test]
async fn put_bucket_overwrite_config_wire_format() -> Result<()> {
    const EXPECTED_BODY: &str = "<OverwriteConfiguration><Rule><ID>rule-001</ID><Action>forbid</Action><Prefix>a/</Prefix><Suffix>.txt</Suffix><Principals><Principal>1234567890123456</Principal></Principals></Rule><Rule><ID>rule-002</ID><Action>forbid</Action><Prefix>images/</Prefix></Rule></OverwriteConfiguration>";

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), Some("examplebucket"))?;

    let exchange = async {
        let request = client.put_bucket_overwrite_config(overwrite_configuration());
        let (captured, result) = tokio::join!(capture_request(listener, EMPTY_OK), request);
        result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>(captured)
    };
    let captured = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "PUT /examplebucket/?overwriteConfig HTTP/1.1");
    assert_eq!(header(&captured, "content-type"), "application/xml");
    assert_eq!(header(&captured, "content-md5"), "qUzp3acWr/e1lCiHfwedDg==");
    assert_eq!(captured.body.as_slice(), EXPECTED_BODY.as_bytes());
    Ok(())
}

#[tokio::test]
async fn get_bucket_overwrite_config_decodes_empty_rule_filters() -> Result<()> {
    let response_body = r#"<OverwriteConfiguration>
  <Rule>
    <ID>rule-001</ID>
    <Action>forbid</Action>
    <Prefix>a/</Prefix>
    <Suffix>.txt</Suffix>
    <Principals><Principal>1234567890123456</Principal></Principals>
  </Rule>
  <Rule>
    <ID>rule-002</ID>
    <Action>forbid</Action>
    <Prefix>images/</Prefix>
    <Suffix/>
    <Principals/>
  </Rule>
</OverwriteConfiguration>"#;
    let response = xml_response(response_body);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), Some("examplebucket"))?;

    let exchange = async {
        let request = client.get_bucket_overwrite_config();
        let (captured, result) = tokio::join!(capture_request(listener, &response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, configuration) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "GET /examplebucket/?overwriteConfig HTTP/1.1");
    assert_eq!(header(&captured, "content-md5"), "1B2M2Y8AsgTpgAmY7PhCfg==");
    assert_eq!(configuration.rules.len(), 2);
    assert_eq!(configuration.rules[0].action, "forbid");
    assert_eq!(
        configuration.rules[0].principals.as_ref().unwrap().principals,
        vec!["1234567890123456".to_string()]
    );
    assert!(
        configuration.rules[1]
            .principals
            .as_ref()
            .is_none_or(|principals| principals.principals.is_empty())
    );
    Ok(())
}

fn add_tag_job_request() -> CreateJobRequest {
    CreateJobRequest {
        confirmation_required: Some(true),
        operation: BatchOperation {
            add_object_tagging: Some(AddObjectTagging::new(vec![ossify::ops::common::Tag::new(
                "Department",
                "Engineering",
            )])),
            ..Default::default()
        },
        report: BatchJobReport {
            bucket: "report-bucket".to_string(),
            enabled: true,
            prefix: Some("reports/".to_string()),
            report_scope: Some("AllTasks".to_string()),
            format: None,
        },
        client_request_token: "add-tag-job-001".to_string(),
        manifest: Some(BatchJobManifest {
            location: BatchJobManifestLocation {
                etag: Some("d41d8cd98f00b204e9800998ecf8427e".to_string()),
                bucket: "manifest-bucket".to_string(),
                object: "manifest.csv".to_string(),
                version_id: None,
            },
            spec: BatchJobManifestSpec {
                fields: Some("Bucket,Key".to_string()),
                format: "OSS_BatchOperations_CSV_20250611".to_string(),
            },
        }),
        key_prefix_manifest_generator: None,
        description: Some("Add tags".to_string()),
        priority: 10,
        role_arn: "arn:acs:ram::1234567890123456:role/BatchRole".to_string(),
    }
}

#[tokio::test]
async fn create_job_is_service_scoped_and_sends_documented_xml() -> Result<()> {
    const EXPECTED_BODY: &str = "<CreateJobRequest><ConfirmationRequired>true</ConfirmationRequired><Operation><AddObjectTagging><TagSet><Tag><Key>Department</Key><Value>Engineering</Value></Tag></TagSet></AddObjectTagging></Operation><Report><Bucket>report-bucket</Bucket><Enabled>true</Enabled><Prefix>reports/</Prefix><ReportScope>AllTasks</ReportScope></Report><ClientRequestToken>add-tag-job-001</ClientRequestToken><Manifest><Location><ETag>d41d8cd98f00b204e9800998ecf8427e</ETag><Bucket>manifest-bucket</Bucket><Object>manifest.csv</Object></Location><Spec><Fields>Bucket,Key</Fields><Format>OSS_BatchOperations_CSV_20250611</Format></Spec></Manifest><Description>Add tags</Description><Priority>10</Priority><RoleArn>arn:acs:ram::1234567890123456:role/BatchRole</RoleArn></CreateJobRequest>";
    let response = xml_response("<CreateJobResult><JobId>job-id</JobId></CreateJobResult>");

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    // The bucket is deliberately set: Service scope must ignore it.
    let client = test_client(&format!("http://{address}"), Some("ignored-bucket"))?;

    let exchange = async {
        let request = client.create_job(add_tag_job_request());
        let (captured, result) = tokio::join!(capture_request(listener, &response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(captured.request_line, "POST /?batchJob HTTP/1.1");
    assert_eq!(header(&captured, "host"), address.as_str());
    assert_eq!(header(&captured, "content-type"), "application/xml");
    assert!(!captured.headers.contains_key("content-md5"));
    assert_eq!(captured.body.as_slice(), EXPECTED_BODY.as_bytes());
    assert_eq!(result.job_id, "job-id");
    Ok(())
}

#[tokio::test]
async fn describe_job_encodes_base64_id_and_decodes_failure_reasons() -> Result<()> {
    let job_id = "MzRjZGU2NGQ3YTY5NGRhMTkxZmZhYzY5OTM5YTcxYWU=";
    let response_body = r#"<DescribeJobResult>
  <Job>
    <ConfirmationRequired>false</ConfirmationRequired>
    <CreationTime>1749983400</CreationTime>
    <FailureReasons><JobFailure /></FailureReasons>
    <JobId>MzRjZGU2NGQ3YTY5NGRhMTkxZmZhYzY5OTM5YTcxYWU=</JobId>
    <Operation><RestoreObject><Days>7</Days><Tier>Standard</Tier></RestoreObject></Operation>
    <Report><Bucket>report-bucket</Bucket><Enabled>true</Enabled><Prefix>reports/</Prefix><ReportScope>AllTasks</ReportScope></Report>
    <Priority>10</Priority>
    <ProgressSummary>
      <NumberOfTasksFailed>0</NumberOfTasksFailed>
      <NumberOfTasksSucceeded>1000</NumberOfTasksSucceeded>
      <Timers><ElapsedTimeInActiveSeconds>-1</ElapsedTimeInActiveSeconds></Timers>
      <TotalNumberOfTasks>1000</TotalNumberOfTasks>
    </ProgressSummary>
    <Status>Complete</Status>
    <TerminationDate>1749987000</TerminationDate>
  </Job>
</DescribeJobResult>"#;
    let response = xml_response(response_body);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), None)?;

    let exchange = async {
        let request = client.describe_job(job_id);
        let (captured, result) = tokio::join!(capture_request(listener, &response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(
        captured.request_line,
        "GET /?batchJob&batchJobId=MzRjZGU2NGQ3YTY5NGRhMTkxZmZhYzY5OTM5YTcxYWU%3D HTTP/1.1"
    );
    assert_eq!(result.job.status.as_deref(), Some("Complete"));
    assert!(
        result
            .job
            .operation
            .as_ref()
            .unwrap()
            .restore_object
            .as_ref()
            .is_some()
    );
    assert_eq!(result.job.failure_reasons.as_ref().unwrap().job_failures.len(), 1);
    Ok(())
}

#[tokio::test]
async fn list_jobs_paginates_with_sorted_encoded_query() -> Result<()> {
    let response_body = r#"<ListJobsResult>
  <NextToken>next-page</NextToken>
  <Jobs>
    <Job>
      <CreationTime>1761666548</CreationTime>
      <Description>demo</Description>
      <JobId>job-1</JobId>
      <Operation>PutObjectTagging</Operation>
      <Priority>10</Priority>
      <Status>Complete</Status>
      <TerminationDate>1761667000</TerminationDate>
    </Job>
  </Jobs>
</ListJobsResult>"#;
    let response = xml_response(response_body);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), None)?;

    let exchange = async {
        let request = client.list_jobs(Some(
            ListJobsParams::new()
                .batch_job_statuses("Complete")
                .continuation_token("next+/=?#-")
                .max_keys(10),
        ));
        let (captured, result) = tokio::join!(capture_request(listener, &response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;

    assert_eq!(
        captured.request_line,
        "GET /?batchJob&batchJobStatuses=Complete&continuation-token=next%2B%2F%3D%3F%23-&max-keys=10 HTTP/1.1"
    );
    assert_eq!(result.next_token.as_deref(), Some("next-page"));
    assert_eq!(result.jobs.len(), 1);
    assert_eq!(result.jobs[0].job_id.as_deref(), Some("job-1"));
    assert_eq!(result.jobs[0].creation_time, Some(1761666548));
    Ok(())
}

#[tokio::test]
async fn update_job_priority_and_status_use_post_queries() -> Result<()> {
    let priority_response = xml_response(
        "<UpdateJobPriorityResult><JobId>job-1</JobId><Priority>20</Priority></UpdateJobPriorityResult>",
    );
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), None)?;
    let exchange = async {
        let request = client.update_job_priority("job-1", 20);
        let (captured, result) = tokio::join!(capture_request(listener, &priority_response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;
    assert_eq!(
        captured.request_line,
        "POST /?batchJobId=job-1&batchJobPriority&targetPriority=20 HTTP/1.1"
    );
    assert_eq!(result.priority, 20);

    let status_response = xml_response(
        "<UpdateJobStatusResult><JobId>job-1</JobId><Status>Cancelling</Status><StatusUpdateReason>User requested cancellation</StatusUpdateReason></UpdateJobStatusResult>",
    );
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let client = test_client(&format!("http://{address}"), None)?;
    let exchange = async {
        let request = client.update_job_status(
            "job-1",
            RequestedJobStatus::Cancelled,
            Some("User requested cancellation".to_string()),
        );
        let (captured, result) = tokio::join!(capture_request(listener, &status_response), request);
        let result = result?;
        let captured = captured?;
        Ok::<_, anyhow::Error>((captured, result))
    };
    let (captured, result) = tokio::time::timeout(Duration::from_secs(10), exchange).await??;
    assert_eq!(
        captured.request_line,
        "POST /?batchJobId=job-1&batchJobStatus&requestedJobStatus=Cancelled&statusUpdateReason=User%20requested%20cancellation HTTP/1.1"
    );
    assert_eq!(result.status, "Cancelling");
    Ok(())
}
