mod bridge;
mod color;
mod config;
mod effects;
mod frame;
mod glowworm;
mod stagekit;

use anyhow::Result;
use clap::Parser as _;

use bridge::{run_bridge, run_test};
use config::Config;

fn main() -> Result<()> {
    let config = Config::parse();
    let filter = if config.verbose {
        "yarg_glowworm=debug"
    } else {
        "yarg_glowworm=info"
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(filter))
        .format_timestamp(None)
        .format_target(false)
        .init();

    match config.test_pattern {
        Some(pattern) => run_test(&config, pattern),
        None => run_bridge(&config),
    }
}
