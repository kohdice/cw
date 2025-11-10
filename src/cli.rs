use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "cw")]
#[command(about = "CloudWatch Logs CLI tool", long_about = None)]
pub struct Args {
    /// AWS region to use (overrides environment variables and config file)
    #[arg(short, long, global = true)]
    pub region: Option<String>,

    /// AWS profile to use (overrides AWS_PROFILE environment variable)
    #[arg(short, long, global = true)]
    pub profile: Option<String>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// List CloudWatch log groups
    ListLogGroups {
        /// Filter log groups by pattern (regex: use ^ for prefix, | for multiple patterns)
        #[arg(long)]
        log_group_name_pattern: Option<String>,

        /// Maximum number of log groups to return (1-50)
        #[arg(short, long, default_value = "50", value_parser = clap::value_parser!(i32).range(1..=50))]
        limit: i32,

        /// The token for the next set of items to return (expires after 24 hours)
        #[arg(long)]
        next_token: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_list_log_groups_minimal() {
        let args = Args::try_parse_from(["cw", "list-log-groups"]).unwrap();

        assert_eq!(args.region, None);
        assert_eq!(args.profile, None);

        match args.command {
            Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            } => {
                assert_eq!(log_group_name_pattern, None);
                assert_eq!(limit, 50); // default value
                assert_eq!(next_token, None);
            }
        }
    }

    #[test]
    fn test_parse_list_log_groups_with_pattern() {
        let args = Args::try_parse_from([
            "cw",
            "list-log-groups",
            "--log-group-name-pattern",
            "/aws/lambda/*",
        ])
        .unwrap();

        match args.command {
            Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            } => {
                assert_eq!(log_group_name_pattern, Some("/aws/lambda/*".to_string()));
                assert_eq!(limit, 50);
                assert_eq!(next_token, None);
            }
        }
    }

    #[test]
    fn test_parse_list_log_groups_with_limit() {
        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "10"]).unwrap();

        match args.command {
            Commands::ListLogGroups { limit, .. } => {
                assert_eq!(limit, 10);
            }
        }
    }

    #[test]
    fn test_parse_list_log_groups_with_all_options() {
        let args = Args::try_parse_from([
            "cw",
            "--region",
            "us-west-2",
            "--profile",
            "production",
            "list-log-groups",
            "--log-group-name-pattern",
            "/aws/lambda/*",
            "--limit",
            "25",
            "--next-token",
            "token123",
        ])
        .unwrap();

        assert_eq!(args.region, Some("us-west-2".to_string()));
        assert_eq!(args.profile, Some("production".to_string()));

        match args.command {
            Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            } => {
                assert_eq!(log_group_name_pattern, Some("/aws/lambda/*".to_string()));
                assert_eq!(limit, 25);
                assert_eq!(next_token, Some("token123".to_string()));
            }
        }
    }

    #[test]
    fn test_limit_validation_within_range() {
        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "1"]).unwrap();

        match args.command {
            Commands::ListLogGroups { limit, .. } => {
                assert_eq!(limit, 1);
            }
        }

        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "50"]).unwrap();

        match args.command {
            Commands::ListLogGroups { limit, .. } => {
                assert_eq!(limit, 50);
            }
        }
    }

    #[test]
    fn test_limit_validation_out_of_range() {
        let result = Args::try_parse_from(["cw", "list-log-groups", "--limit", "0"]);
        assert!(result.is_err());

        let result = Args::try_parse_from(["cw", "list-log-groups", "--limit", "51"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_global_options_before_subcommand() {
        let args =
            Args::try_parse_from(["cw", "--region", "ap-northeast-1", "list-log-groups"]).unwrap();

        assert_eq!(args.region, Some("ap-northeast-1".to_string()));
    }

    #[test]
    fn test_global_options_short_form() {
        let args = Args::try_parse_from(["cw", "-r", "eu-west-1", "-p", "dev", "list-log-groups"])
            .unwrap();

        assert_eq!(args.region, Some("eu-west-1".to_string()));
        assert_eq!(args.profile, Some("dev".to_string()));
    }
}
