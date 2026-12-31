// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--mcp-stdio") {
        let code = axpp300s_studio_lib::run_mcp_stdio(&args);
        std::process::exit(code);
    }
    axpp300s_studio_lib::run()
}
