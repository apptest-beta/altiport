//! See the build script of the app: scripts call each other many levels deep.
fn main() { println!("cargo:rerun-if-changed=build.rs"); println!("cargo:rustc-link-arg-examples=/STACK:67108864"); println!("cargo:rustc-link-arg-tests=/STACK:67108864") }
