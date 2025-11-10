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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_log_group_type_conversion() {
        // Test that LogGroupType can be created with all fields
        let log_group = LogGroupType {
            log_group_name: Some("/aws/lambda/my-function".to_string()),
            creation_time: Some(1609459200000),
            retention_in_days: Some(7),
            stored_bytes: Some(1024),
            arn: Some(
                "arn:aws:logs:us-east-1:123456789012:log-group:/aws/lambda/my-function".to_string(),
            ),
        };

        assert_eq!(
            log_group.log_group_name,
            Some("/aws/lambda/my-function".to_string())
        );
        assert_eq!(log_group.creation_time, Some(1609459200000));
        assert_eq!(log_group.retention_in_days, Some(7));
        assert_eq!(log_group.stored_bytes, Some(1024));
    }

    #[test]
    fn test_log_group_type_with_none_fields() {
        // Test that LogGroupType can be created with None fields
        let log_group = LogGroupType {
            log_group_name: Some("/aws/lambda/my-function".to_string()),
            creation_time: None,
            retention_in_days: None,
            stored_bytes: None,
            arn: None,
        };

        assert_eq!(
            log_group.log_group_name,
            Some("/aws/lambda/my-function".to_string())
        );
        assert_eq!(log_group.creation_time, None);
        assert_eq!(log_group.retention_in_days, None);
        assert_eq!(log_group.stored_bytes, None);
        assert_eq!(log_group.arn, None);
    }

    #[test]
    fn test_list_log_groups_structure() {
        // Test that ListLogGroups can be created
        let log_groups = vec![LogGroupType {
            log_group_name: Some("/aws/lambda/function1".to_string()),
            creation_time: Some(1609459200000),
            retention_in_days: Some(7),
            stored_bytes: Some(1024),
            arn: None,
        }];

        let list = ListLogGroups {
            log_groups: log_groups.clone(),
            next_token: Some("next-token".to_string()),
        };

        assert_eq!(list.log_groups.len(), 1);
        assert_eq!(
            list.log_groups[0].log_group_name,
            Some("/aws/lambda/function1".to_string())
        );
        assert_eq!(list.next_token, Some("next-token".to_string()));
    }

    #[test]
    fn test_vec_capacity_allocation() {
        // Test that Vec::with_capacity allocates correctly
        for capacity in [1, 10, 25, 50] {
            let vec: Vec<LogGroupType> = Vec::with_capacity(capacity);
            assert!(vec.capacity() >= capacity);
            assert_eq!(vec.len(), 0);
        }
    }
}
