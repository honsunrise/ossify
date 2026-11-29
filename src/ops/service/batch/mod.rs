//! OSS batch-operation job APIs.
//!
//! Batch jobs execute an operation over a manifest of objects. The control
//! plane is account-level: requests are sent to the regional endpoint
//! (`oss-{region}.aliyuncs.com`), not to a bucket host, and the client does
//! not need a bucket.
//!
//! Endpoints:
//!
//! - `POST /?batchJob` — [`CreateJob`]
//! - `GET /?batchJob&batchJobId=...` — [`DescribeJob`]
//! - `GET /?batchJob&...` — [`ListJobs`]
//! - `POST /?batchJobPriority&...` — [`UpdateJobPriority`]
//! - `POST /?batchJobStatus&...` — [`UpdateJobStatus`]
//!
//! Batch operations are available only in the regions documented by OSS
//! (currently Hangzhou, Singapore, and Frankfurt are fully open; other
//! regions require an application).

mod create_job;
mod describe_job;
mod list_jobs;
mod types;
mod update_job_priority;
mod update_job_status;

pub use create_job::*;
pub use describe_job::*;
pub use list_jobs::*;
pub use types::*;
pub use update_job_priority::*;
pub use update_job_status::*;

/// Cohesive trait for the batch-operation job family.
pub trait BatchOperations:
    CreateJobOps + DescribeJobOps + ListJobsOps + UpdateJobPriorityOps + UpdateJobStatusOps
{
}

impl<T> BatchOperations for T where
    T: CreateJobOps + DescribeJobOps + ListJobsOps + UpdateJobPriorityOps + UpdateJobStatusOps
{
}
