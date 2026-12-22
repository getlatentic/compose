// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    compose_lib::cli::on_path::follow_link();
    let args: Vec<String> = std::env::args().collect();
    if compose_lib::cli::is_cli_launch(&args) {
        return compose_lib::cli::run(args);
    }
    compose_lib::run();
    std::process::ExitCode::SUCCESS
}
