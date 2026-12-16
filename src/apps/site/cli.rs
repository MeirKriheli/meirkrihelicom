use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};
use lahak::core::app::CliCommandHandler;
use lahak::core::configuration::Settings;
use lahak::core::db::{get_db_conn, ConnOpts};

use super::import::{default_content_dir, import_hugo_content, render_all_content};

/// CLI handler for site content commands.
pub struct SiteCliHandler;

/// Commands contributed by the site app.
pub fn get_commands() -> Vec<Command> {
    vec![
        Command::new("import-hugo")
            .about("Import the legacy Hugo content tree into PostgreSQL")
            .arg(
                Arg::new("content-dir")
                    .long("content-dir")
                    .value_name("DIR")
                    .value_parser(clap::value_parser!(PathBuf))
                    .default_value("content")
                    .help("Legacy Hugo content directory"),
            ),
        Command::new("render-content")
            .about("Re-render all stored Markdown/HTML content"),
    ]
}

#[async_trait::async_trait]
impl CliCommandHandler for SiteCliHandler {
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &ArgMatches,
        settings: &Settings,
    ) {
        match command_name {
            "import-hugo" => {
                let content_dir = matches
                    .get_one::<PathBuf>("content-dir")
                    .cloned()
                    .unwrap_or_else(default_content_dir);
                let pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
                match import_hugo_content(&pool, &content_dir).await {
                    Ok(stats) => {
                        println!(
                            "Imported {} posts ({} translations), {} tags, {} pages ({} translations), {} talks ({} translations)",
                            stats.posts,
                            stats.post_translations,
                            stats.tags,
                            stats.pages,
                            stats.page_translations,
                            stats.talks,
                            stats.talk_translations
                        );
                    }
                    Err(error) => {
                        eprintln!("Import failed: {error}");
                        std::process::exit(1);
                    }
                }
            }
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
