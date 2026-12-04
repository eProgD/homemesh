//! Gateway program for Linux.

#[cfg(target_os = "linux")]
mod adapter;
#[cfg(any(target_os = "linux", all(unix, test)))]
mod config;
#[cfg(any(target_os = "linux", all(unix, test)))]
mod identity;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("The Gateway runs on Linux only.");
    std::process::exit(1);
}
