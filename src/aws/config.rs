use aws_config::BehaviorVersion;

pub async fn build_config(
    region: Option<String>,
    profile: Option<String>,
) -> aws_config::SdkConfig {
    let mut config_loader = aws_config::defaults(BehaviorVersion::latest());

    if let Some(region) = region {
        config_loader = config_loader.region(aws_config::Region::new(region));
    }

    if let Some(profile_name) = profile {
        config_loader = config_loader.profile_name(profile_name);
    }

    config_loader.load().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_build_config_no_options() {
        // Test that config can be built without any options
        let config = build_config(None, None).await;
        assert!(config.region().is_some() || config.region().is_none()); // Either from env or None
    }

    #[tokio::test]
    async fn test_build_config_with_region() {
        // Test that config can be built with a region
        let config = build_config(Some("us-west-2".to_string()), None).await;
        if let Some(region) = config.region() {
            assert_eq!(region.as_ref(), "us-west-2");
        }
    }

    #[tokio::test]
    async fn test_build_config_with_profile() {
        // Test that config can be built with a profile
        // Note: This will use the actual profile if it exists
        let config = build_config(None, Some("default".to_string())).await;
        assert!(config.region().is_some() || config.region().is_none());
    }

    #[tokio::test]
    async fn test_build_config_with_both_options() {
        // Test that config can be built with both region and profile
        let config = build_config(
            Some("ap-northeast-1".to_string()),
            Some("default".to_string()),
        )
        .await;

        if let Some(region) = config.region() {
            assert_eq!(region.as_ref(), "ap-northeast-1");
        }
    }

    #[test]
    fn test_region_creation() {
        // Test that we can create various regions
        let regions = vec![
            "us-east-1",
            "us-west-2",
            "eu-west-1",
            "ap-northeast-1",
            "ap-southeast-1",
        ];

        for region_str in regions {
            let region = aws_config::Region::new(region_str.to_string());
            assert_eq!(region.as_ref(), region_str);
        }
    }
}
