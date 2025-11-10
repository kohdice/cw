use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct LogGroupType {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_group_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creation_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retention_in_days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arn: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct ListLogGroups {
    pub log_groups: Vec<LogGroupType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_token: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FilteredLogEvent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_stream_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ingestion_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FilterLogEvents {
    pub events: Vec<FilteredLogEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_token: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_log_group_type_serialization() {
        let log_group = LogGroupType {
            log_group_name: Some("/aws/lambda/my-function".to_string()),
            creation_time: Some(1609459200000),
            retention_in_days: Some(7),
            stored_bytes: Some(1024),
            arn: Some(
                "arn:aws:logs:us-east-1:123456789012:log-group:/aws/lambda/my-function".to_string(),
            ),
        };

        let json = serde_json::to_string(&log_group).unwrap();
        assert!(json.contains("\"LogGroupName\""));
        assert!(json.contains("\"CreationTime\""));
        assert!(json.contains("\"RetentionInDays\""));
        assert!(json.contains("\"StoredBytes\""));
        assert!(json.contains("\"Arn\""));
    }

    #[test]
    fn test_log_group_type_deserialization() {
        let json = r#"{
            "LogGroupName": "/aws/lambda/my-function",
            "CreationTime": 1609459200000,
            "RetentionInDays": 7,
            "StoredBytes": 1024,
            "Arn": "arn:aws:logs:us-east-1:123456789012:log-group:/aws/lambda/my-function"
        }"#;

        let log_group: LogGroupType = serde_json::from_str(json).unwrap();
        assert_eq!(
            log_group.log_group_name,
            Some("/aws/lambda/my-function".to_string())
        );
        assert_eq!(log_group.creation_time, Some(1609459200000));
        assert_eq!(log_group.retention_in_days, Some(7));
        assert_eq!(log_group.stored_bytes, Some(1024));
    }

    #[test]
    fn test_log_group_type_skip_none_fields() {
        let log_group = LogGroupType {
            log_group_name: Some("/aws/lambda/my-function".to_string()),
            creation_time: None,
            retention_in_days: None,
            stored_bytes: None,
            arn: None,
        };

        let json = serde_json::to_string(&log_group).unwrap();
        assert!(json.contains("\"LogGroupName\""));
        assert!(!json.contains("\"CreationTime\""));
        assert!(!json.contains("\"RetentionInDays\""));
        assert!(!json.contains("\"StoredBytes\""));
        assert!(!json.contains("\"Arn\""));
    }

    #[test]
    fn test_list_log_groups_serialization() {
        let list = ListLogGroups {
            log_groups: vec![
                LogGroupType {
                    log_group_name: Some("/aws/lambda/function1".to_string()),
                    creation_time: Some(1609459200000),
                    retention_in_days: Some(7),
                    stored_bytes: Some(1024),
                    arn: None,
                },
                LogGroupType {
                    log_group_name: Some("/aws/lambda/function2".to_string()),
                    creation_time: Some(1609459300000),
                    retention_in_days: Some(14),
                    stored_bytes: Some(2048),
                    arn: None,
                },
            ],
            next_token: Some("next-page-token".to_string()),
        };

        let json = serde_json::to_string(&list).unwrap();
        assert!(json.contains("\"LogGroups\""));
        assert!(json.contains("\"NextToken\""));
        assert!(json.contains("function1"));
        assert!(json.contains("function2"));
    }

    #[test]
    fn test_list_log_groups_deserialization() {
        let json = r#"{
            "LogGroups": [
                {
                    "LogGroupName": "/aws/lambda/function1",
                    "CreationTime": 1609459200000,
                    "RetentionInDays": 7,
                    "StoredBytes": 1024
                }
            ],
            "NextToken": "next-page-token"
        }"#;

        let list: ListLogGroups = serde_json::from_str(json).unwrap();
        assert_eq!(list.log_groups.len(), 1);
        assert_eq!(
            list.log_groups[0].log_group_name,
            Some("/aws/lambda/function1".to_string())
        );
        assert_eq!(list.next_token, Some("next-page-token".to_string()));
    }

    #[test]
    fn test_list_log_groups_empty() {
        let list = ListLogGroups {
            log_groups: vec![],
            next_token: None,
        };

        let json = serde_json::to_string(&list).unwrap();
        assert!(json.contains("\"LogGroups\""));
        assert!(!json.contains("\"NextToken\""));

        let deserialized: ListLogGroups = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.log_groups.len(), 0);
        assert_eq!(deserialized.next_token, None);
    }
}
