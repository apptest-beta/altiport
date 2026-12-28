//! Scripts of large aircraft call each other many levels deep, and Windows gives a program's first thread only one megabyte for that.
fn main() { println!("cargo:rerun-if-changed=build.rs"); println!("cargo:rustc-link-arg-bins=/STACK:67108864"); println!("cargo:rustc-link-arg-examples=/STACK:67108864") }
