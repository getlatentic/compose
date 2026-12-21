//! `e2e-bridge <profile-dir>` — see `compose_lib::e2e_bridge`.

fn main() {
    let Some(profile) = std::env::args().nth(1) else {
        eprintln!("usage: e2e-bridge <profile-dir>");
        std::process::exit(2);
    };
    if let Err(error) = compose_lib::e2e_bridge::serve(std::path::Path::new(&profile)) {
        eprintln!("e2e-bridge: {error}");
        std::process::exit(1);
    }
}
