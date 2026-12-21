//! Writes the app icon to the given path. Used when building the installer.

fn main() -> std::io::Result<()> {
    let path = std::env::args_os().nth(1).expect("usage: icon <PATH>");
    std::fs::write(path, screenshift::icon::ico(&[16, 20, 24, 32, 48, 64, 256]))
}
