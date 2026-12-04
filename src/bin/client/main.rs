//! Console client for Windows.

#[cfg(windows)]
mod adapter;
#[cfg(windows)]
mod identity;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The client runs on Windows only.");
    std::process::exit(1);
}
