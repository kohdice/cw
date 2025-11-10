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
