use crate::models::{ListLogGroups, LogGroupType};
use anyhow::{Context, Result};
use aws_sdk_cloudwatchlogs::Client;

/// Fetches a page of CloudWatch log groups
///
/// # Arguments
///
/// * `client` - AWS CloudWatch Logs client
/// * `log_group_name_pattern` - Optional pattern to filter log groups (supports regex: ^ for prefix, | for OR)
/// * `limit` - Maximum number of log groups to return (1-50)
/// * `next_token` - Optional pagination token to start from
///
/// # Returns
///
/// A ListLogGroups containing the log groups and optional next token for the next page
///
/// # Errors
///
/// Returns an error if the AWS API call fails.
pub async fn list_log_groups(
    client: &Client,
    log_group_name_pattern: Option<String>,
    limit: i32,
    next_token: Option<String>,
) -> Result<ListLogGroups> {
    let limit = limit.clamp(1, 50);
    let capacity = limit.min(50) as usize;

    let mut request = client.describe_log_groups().limit(limit);

    if let Some(pattern) = log_group_name_pattern {
        request = request.log_group_name_pattern(pattern);
    }

    if let Some(token) = next_token {
        request = request.next_token(token);
    }

    let response = request
        .send()
        .await
        .context("Failed to list log groups from CloudWatch Logs")?;

    let mut log_groups = Vec::with_capacity(capacity);

    for log_group in response.log_groups() {
        log_groups.push(LogGroupType {
            log_group_name: log_group.log_group_name().map(String::from),
            creation_time: log_group.creation_time(),
            retention_in_days: log_group.retention_in_days(),
            stored_bytes: log_group.stored_bytes(),
            arn: log_group.arn().map(String::from),
        });
    }

    Ok(ListLogGroups {
        log_groups,
        next_token: response.next_token().map(String::from),
    })
}
