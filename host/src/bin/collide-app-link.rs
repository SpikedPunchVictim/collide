//! The Linux end of the app of Windows (`collide_host::app_link`). On other systems than Linux it has nothing to do.

use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(collide_host::app_link::run(&args))
}

#[cfg(not(target_os = "linux"))]
fn main() -> ExitCode {
    eprintln!("collide-app-link runs in a Linux distribution of WSL 2, for the app of Windows");
    ExitCode::FAILURE
}
