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
