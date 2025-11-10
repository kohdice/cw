mod aws;
mod cli;
mod models;
mod tui;

use anyhow::{Context, Result};
use aws_sdk_cloudwatchlogs::Client;
use clap::Parser;

pub async fn run() -> Result<()> {
    let args = cli::Args::parse();

    let config = aws::config::build_config(args.region, args.profile).await;
    let client = Client::new(&config);

    match args.command {
        None => {
            tui::run_tui(&client).await?;
        }
        Some(command) => match command {
            cli::Commands::ListLogGroups {
                log_group_name_pattern,
                limit,
                next_token,
            } => {
                let output = aws::cloudwatch::list_log_groups(
                    &client,
                    log_group_name_pattern,
                    limit,
                    next_token,
                )
                .await?;

                let json_output = serde_json::to_string_pretty(&output)
                    .context("Failed to serialize output to JSON")?;
                println!("{json_output}");
            }
            cli::Commands::FilterLogEvents {
                log_group_name,
                filter_pattern,
                start_time,
                end_time,
                limit,
                next_token,
            } => {
                let output = aws::cloudwatch::filter_log_events(
                    &client,
                    log_group_name,
                    filter_pattern,
                    start_time,
                    end_time,
                    limit,
                    next_token,
                )
                .await?;

                let json_output = serde_json::to_string_pretty(&output)
                    .context("Failed to serialize output to JSON")?;
                println!("{json_output}");
            }
        },
    };

    Ok(())
}
