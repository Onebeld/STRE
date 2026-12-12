use std::path::Path;
use cargo_lock::Lockfile;

const WANTED_DEPS: &[&str] = &[
    "gpui-kit",
    "pleasant-gpui"
];

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        insert_icon();
    }

    get_dependencies();
}

fn insert_icon() {
    let mut res = winresource::WindowsResource::new();

    res.set_icon("assets/stre.ico");
    res.compile().expect("Failed to embed the icon into the .exe file")
}

fn get_dependencies() {
    let lock_path = if Path::new("Cargo.lock").exists() {
        "Cargo.lock"
    } else {
        "../../Cargo.lock"
    };

    println!("cargo:rerun-if-changed={}", lock_path);

    let lockfile = Lockfile::load(lock_path).expect("Failed to load Cargo.lock");

    for &dep_name in WANTED_DEPS {
        let version = lockfile
            .packages
            .iter()
            .find(|p| p.name.as_str() == dep_name)
            .map(|p| p.version.to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let env_key = format!(
            "DEP_VER_{}",
            dep_name.to_uppercase().replace('-', "_")
        );
        println!("cargo:rustc-env={}={}", env_key, version);
    }
}