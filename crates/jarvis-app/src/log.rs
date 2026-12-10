use simple_log::LogConfigBuilder;

use crate::config;
use crate::APP_LOG_DIR;

pub fn init_logging() -> Result<(), String> {
    // configure logging
    let builder = LogConfigBuilder::builder()
        .path(format!(
            "{}/{}",
            APP_LOG_DIR.get().unwrap().display(),
            config::LOG_FILE_NAME
        ))
        .size(1 * 100)
        .roll_count(10)
        .time_format("%Y-%m-%d %H:%M:%S.%f")
        .level("debug")?
        .output_file();
    // release builds have no console (see main.rs); the GUI shows the log file instead
    let config = if cfg!(debug_assertions) { builder.output_console() } else { builder }.build();

    simple_log::new(config)?;

    Ok(())
}
