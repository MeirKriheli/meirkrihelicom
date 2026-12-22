//! CLI entry point with a custom server assembly that applies the site CSP.

use std::path::PathBuf;

use lahak::clap::{Arg, ArgAction, ArgMatches, Command};
use lahak::core::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};
use lahak::core::checks::{fails_at, CheckLevel};
use lahak::core::cli::{Args, CliMetadata};
use lahak::core::configuration::{self, Settings};
use lahak::core::telemetry::{get_subscriber, init_subscriber};

/// Run the site CLI using this crate's package metadata.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = lahak::tokio::runtime::Runtime::new()?;
    runtime.block_on(run_async())
}

async fn run_async() -> Result<(), Box<dyn std::error::Error>> {
    let config_path = config_path_from_args();
    let settings = configuration::get_configuration(&config_path)
        .map_err(|error| format!("configuration error: {error}"))?;

    let registrations = crate::apps::register_apps(&settings);
    let checking = command_requested("check");

    let mut commands = CliCommandRegistry::default();
    if !checking {
        commands.register_apps(&registrations)?;
    }
    lahak::core::cli::commands::register(&mut commands);
    register_host_commands(&mut commands);

    let metadata = CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
        .with_about(env!("CARGO_PKG_DESCRIPTION"));
    let args = Args::parse_with(&commands, metadata);

    if args.command.as_deref() != Some("check") {
        settings
            .validate()
            .map_err(|error| format!("configuration error: {error}"))?;
    }

    init_subscriber(get_subscriber("info".to_owned()));

    match args.command.as_deref() {
        Some(command_name) => {
            let dispatched = commands
                .dispatch(
                    command_name,
                    args.get_subcommand_matches(),
                    &settings,
                    &registrations,
                )
                .await;
            if !dispatched {
                return Err(format!("unknown command: {command_name}").into());
            }
        }
        None => {
            return Err("no command provided; run with --help to list available commands".into());
        }
    }
    Ok(())
}

struct RunServerCommand;

#[lahak::async_trait]
impl HostCliCommandHandler for RunServerCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        matches: &ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        if !matches.get_flag("skip-checks") {
            let strict = matches.get_flag("strict");
            let messages = lahak::checks::run_server_checks(
                settings,
                registrations,
                strict || settings.application.production,
            )
            .await;
            if !messages.is_empty() {
                lahak::checks::print_check_messages(&messages);
            }
            let fail_level = if strict {
                CheckLevel::Warning
            } else {
                CheckLevel::Error
            };
            if fails_at(&messages, fail_level) {
                std::process::exit(1);
            }
        }

        let (listener, app, session_store) =
            crate::server::build_application(settings, registrations).await;
        let app = if settings.application.production {
            app.layer(lahak::axum::middleware::from_fn(
                crate::security::apply_security_headers,
            ))
        } else {
            app
        };
        lahak::core::cli::run_server::run_server(settings, listener, app, session_store).await;
    }
}

struct ShowRoutesCommand;

#[lahak::async_trait]
impl HostCliCommandHandler for ShowRoutesCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        _matches: &ArgMatches,
        _settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        let mut routes = Vec::new();
        for app in registrations {
            for route in app.url_routes().routes() {
                routes.push((
                    Some(format!("{}:{}", app.id(), route.name())),
                    lahak::core::urls::join_root(app.url_root(), route.path()),
                ));
            }
            for path in app.url_routes().unnamed_routes() {
                routes.push((
                    None,
                    lahak::core::urls::join_root(app.url_root(), path),
                ));
            }
        }
        let name_width = routes
            .iter()
            .map(|(name, _)| name.as_deref().unwrap_or("-").chars().count())
            .max()
            .unwrap_or(0)
            .max("NAME".len());
        println!("{:<name_width$}  PATH", "NAME");
        for (name, path) in &routes {
            println!(
                "{:<name_width$}  {}",
                name.as_deref().unwrap_or("-"),
                path
            );
        }
        println!();
        println!("{} routes", routes.len());
    }
}

fn register_host_commands(registry: &mut CliCommandRegistry) {
    registry.register(
        Command::new("run-server")
            .about("Run the http server")
            .arg(
                Arg::new("skip-checks")
                    .long("skip-checks")
                    .action(ArgAction::SetTrue)
                    .help("Skip project checks before starting the server"),
            )
            .arg(
                Arg::new("strict")
                    .long("strict")
                    .action(ArgAction::SetTrue)
                    .help("Run deployment checks and fail on warnings"),
            ),
        RunServerCommand,
    );
    registry.register(
        Command::new("show-routes").about("List registered routes"),
        ShowRoutesCommand,
    );
    registry.register(lahak::checks::check_command(), lahak::checks::CheckCommand);
}

fn command_requested(name: &str) -> bool {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-c" || arg == "--config" {
            args.next();
            continue;
        }
        if arg.starts_with("--config=") || arg.starts_with('-') {
            continue;
        }
        return arg == name;
    }
    false
}

fn config_path_from_args() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-c" || arg == "--config" {
            return args.next().map(PathBuf::from);
        }
        if let Some(value) = arg.strip_prefix("--config=") {
            return Some(PathBuf::from(value));
        }
    }
    None
}
