//! `e2e-native <profile-dir>` — see `compose_lib::e2e_native`.

fn main() {
    let Some(profile) = std::env::args().nth(1) else {
        eprintln!("usage: e2e-native <profile-dir>");
        std::process::exit(2);
    };
    if let Err(error) = compose_lib::e2e_native::run(std::path::PathBuf::from(profile)) {
        eprintln!("e2e-native: {error}");
        std::process::exit(1);
    }
}
