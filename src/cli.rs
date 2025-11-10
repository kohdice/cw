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
    pub command: Option<Commands>,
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

    /// Filter CloudWatch log events
    FilterLogEvents {
        /// The name of the log group to search
        #[arg(long)]
        log_group_name: String,

        /// The filter pattern to use (leave empty for no filter)
        #[arg(long)]
        filter_pattern: Option<String>,

        /// The start of the time range (Unix timestamp in milliseconds)
        #[arg(long)]
        start_time: Option<i64>,

        /// The end of the time range (Unix timestamp in milliseconds)
        #[arg(long)]
        end_time: Option<i64>,

        /// Maximum number of events to return (1-100)
        #[arg(short, long, default_value = "100", value_parser = clap::value_parser!(i32).range(1..=100))]
        limit: i32,

        /// The token for the next set of events to return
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
            Some(Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name_pattern, None);
                assert_eq!(limit, 50); // default value
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected ListLogGroups command"),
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
            Some(Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name_pattern, Some("/aws/lambda/*".to_string()));
                assert_eq!(limit, 50);
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected ListLogGroups command"),
        }
    }

    #[test]
    fn test_parse_list_log_groups_with_limit() {
        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "10"]).unwrap();

        match args.command {
            Some(Commands::ListLogGroups { limit, .. }) => {
                assert_eq!(limit, 10);
            }
            _ => panic!("Expected ListLogGroups command"),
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
            Some(Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name_pattern, Some("/aws/lambda/*".to_string()));
                assert_eq!(limit, 25);
                assert_eq!(next_token, Some("token123".to_string()));
            }
            _ => panic!("Expected ListLogGroups command"),
        }
    }

    #[test]
    fn test_limit_validation_within_range() {
        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "1"]).unwrap();

        match args.command {
            Some(Commands::ListLogGroups { limit, .. }) => {
                assert_eq!(limit, 1);
            }
            _ => panic!("Expected ListLogGroups command"),
        }

        let args = Args::try_parse_from(["cw", "list-log-groups", "--limit", "50"]).unwrap();

        match args.command {
            Some(Commands::ListLogGroups { limit, .. }) => {
                assert_eq!(limit, 50);
            }
            _ => panic!("Expected ListLogGroups command"),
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

    #[test]
    fn test_parse_filter_log_events_minimal() {
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name, "/aws/lambda/my-function");
                assert_eq!(filter_pattern, None);
                assert_eq!(start_time, None);
                assert_eq!(end_time, None);
                assert_eq!(limit, 100); // default value
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_parse_filter_log_events_with_pattern() {
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--filter-pattern",
            "ERROR",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name, "/aws/lambda/my-function");
                assert_eq!(filter_pattern, Some("ERROR".to_string()));
                assert_eq!(start_time, None);
                assert_eq!(end_time, None);
                assert_eq!(limit, 100);
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_parse_filter_log_events_with_global_options() {
        let args = Args::try_parse_from([
            "cw",
            "--region",
            "us-west-2",
            "--profile",
            "production",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--filter-pattern",
            "[ERROR]",
        ])
        .unwrap();

        assert_eq!(args.region, Some("us-west-2".to_string()));
        assert_eq!(args.profile, Some("production".to_string()));

        match args.command {
            Some(Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name, "/aws/lambda/my-function");
                assert_eq!(filter_pattern, Some("[ERROR]".to_string()));
                assert_eq!(start_time, None);
                assert_eq!(end_time, None);
                assert_eq!(limit, 100);
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_parse_filter_log_events_with_time_range() {
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--start-time",
            "1609459200000",
            "--end-time",
            "1609545600000",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name, "/aws/lambda/my-function");
                assert_eq!(filter_pattern, None);
                assert_eq!(start_time, Some(1609459200000));
                assert_eq!(end_time, Some(1609545600000));
                assert_eq!(limit, 100);
                assert_eq!(next_token, None);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_parse_filter_log_events_with_all_options() {
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--filter-pattern",
            "ERROR",
            "--start-time",
            "1609459200000",
            "--end-time",
            "1609545600000",
            "--limit",
            "50",
            "--next-token",
            "token123",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            }) => {
                assert_eq!(log_group_name, "/aws/lambda/my-function");
                assert_eq!(filter_pattern, Some("ERROR".to_string()));
                assert_eq!(start_time, Some(1609459200000));
                assert_eq!(end_time, Some(1609545600000));
                assert_eq!(limit, 50);
                assert_eq!(next_token, Some("token123".to_string()));
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_parse_filter_log_events_with_limit() {
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--limit",
            "10",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents { limit, .. }) => {
                assert_eq!(limit, 10);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }
    }

    #[test]
    fn test_filter_log_events_limit_validation() {
        // Valid range: 1
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--limit",
            "1",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents { limit, .. }) => {
                assert_eq!(limit, 1);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }

        // Valid range: 100
        let args = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--limit",
            "100",
        ])
        .unwrap();

        match args.command {
            Some(Commands::FilterLogEvents { limit, .. }) => {
                assert_eq!(limit, 100);
            }
            _ => panic!("Expected FilterLogEvents command"),
        }

        // Out of range: 0
        let result = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--limit",
            "0",
        ]);
        assert!(result.is_err());

        // Out of range: 101
        let result = Args::try_parse_from([
            "cw",
            "filter-log-events",
            "--log-group-name",
            "/aws/lambda/my-function",
            "--limit",
            "101",
        ]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_no_subcommand() {
        let args = Args::try_parse_from(["cw"]).unwrap();
        assert!(args.command.is_none());
        assert_eq!(args.region, None);
        assert_eq!(args.profile, None);
    }
}
