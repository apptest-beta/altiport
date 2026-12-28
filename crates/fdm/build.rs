use std::path::Path;
fn main() {
    let src = Path::new("../../vendor/jsbsim/src");
    println!("cargo:rerun-if-changed=src/bridge.cpp");
    cc::Build::new().cpp(true).std("c++17").file("src/bridge.cpp").include(src).include(src.join("simgear/xml"))
        .define("JSBSIM_VERSION", "\"1.2.3\"").define("JSBSIM_STATIC_LINK", None).define("XML_STATIC", None).define("_USE_MATH_DEFINES", None).define("NOMINMAX", None)
        .flag_if_supported("/EHsc").flag_if_supported("/bigobj").opt_level(2).warnings(false).compile("jsbbridge");
}
