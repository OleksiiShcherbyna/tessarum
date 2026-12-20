//! Entry point. The terminal itself arrives with milestone M1; for now this only reports the version.

fn main() {
    println!("Tessarum {}", env!("CARGO_PKG_VERSION"));
}
