use std::{fs, path::{Path, PathBuf}};
/// Unfinished files that JSBSim ships but leaves out of its own build.
const SKIP: &[&str] = &["FGMars.cpp", "FGNelderMead.cpp", "FGSimplexTrim.cpp", "FGTrimAnalysis.cpp", "FGTrimAnalysisControl.cpp", "FGTrimmer.cpp"];
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { if !p.ends_with("utilities") { collect(&p, out); } continue; }
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        if (n.ends_with(".cpp") || n.ends_with(".cxx")) && !n.starts_with("JSBSim.") && !SKIP.contains(&&*n) { out.push(p); }
    }
}
fn main() {
    let src = Path::new("../../vendor/jsbsim/src");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../vendor/jsbsim/src/FGFDMExec.cpp");
    println!("cargo:rerun-if-changed=../../vendor/jsbsim/src/models/atmosphere/FGWinds.cpp");
    println!("cargo:rustc-link-lib=ws2_32");
    println!("cargo:rustc-link-lib=wsock32");
    let msis = src.join("models/atmosphere/MSIS");
    // The upper-atmosphere model is C, which `collect` leaves out.
    cc::Build::new().files(["nrlmsise-00.c", "nrlmsise-00_data.c"].map(|f| msis.join(f))).include(&msis).define("_USE_MATH_DEFINES", None).opt_level(2).warnings(false).compile("msis");
    // Compiling JSBSim takes minutes, so its finished libraries are kept. Delete vendor/prebuilt to compile it again.
    let ready = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../vendor/prebuilt");
    println!("cargo:rerun-if-changed={}", ready.display());
    if ready.join("jsbsim.lib").is_file() && ready.join("sgexpat.lib").is_file() {
        println!("cargo:rustc-link-search=native={}", ready.display());
        println!("cargo:rustc-link-lib=static=jsbsim");
        println!("cargo:rustc-link-lib=static=sgexpat");
        return;
    }
    let mut cpp = vec![];
    collect(src, &mut cpp);
    cc::Build::new().cpp(true).std("c++17").files(cpp).include(src).include(src.join("simgear/xml"))
        .define("JSBSIM_VERSION", "\"1.2.3\"").define("JSBSIM_STATIC_LINK", None).define("XML_STATIC", None).define("_USE_MATH_DEFINES", None).define("NOMINMAX", None)
        .define("GEOGRAPHICLIB_SHARED_LIB", "0").flag_if_supported("/EHsc").flag_if_supported("/bigobj").opt_level(2).warnings(false).compile("jsbsim");
    let xml = src.join("simgear/xml");
    cc::Build::new().files(["xmlparse.c", "xmlrole.c", "xmltok.c"].map(|f| xml.join(f))).include(&xml).define("HAVE_EXPAT_CONFIG_H", None).define("XML_STATIC", None).opt_level(2).warnings(false).compile("sgexpat");
}
