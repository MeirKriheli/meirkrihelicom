use lahak::clap::{ArgMatches, Command};
use lahak::core::app::CliCommandHandler;
use lahak::core::configuration::Settings;
use lahak::core::db::{get_db_conn, ConnOpts};

use super::content::render_all_content;

/// CLI handler for site content commands.
pub struct SiteCliHandler;

/// Commands contributed by the site app.
pub fn get_commands() -> Vec<Command> {
    vec![Command::new("render-content").about("Re-render all stored Markdown/HTML content")]
}

#[lahak::async_trait]
impl CliCommandHandler for SiteCliHandler {
    async fn handle_command(
        &self,
        command_name: &str,
        _matches: &ArgMatches,
        settings: &Settings,
    ) {
        match command_name {
            "render-content" => {
                let pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
                if let Err(error) = render_all_content(&pool).await {
                    eprintln!("Render failed: {error}");
                    std::process::exit(1);
                }
                println!("Rendered all content");
            }
            _ => {
                eprintln!("Unknown site command: {command_name}");
            }
        }
    }
}
