use std::env;
use std::path::PathBuf;
use std::process::Command;

const DOMAIN: &str = "ui-workspace";
const LINGUAS: [&str; 3] = ["en", "pl", "de"];

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../..");
    let po_dir = root.join("po");
    println!("cargo:rerun-if-changed={}", po_dir.display());

    for lang in LINGUAS {
        let po = po_dir.join(format!("{lang}.po"));
        println!("cargo:rerun-if-changed={}", po.display());
        let out_dir = root.join("locale").join(lang).join("LC_MESSAGES");
        std::fs::create_dir_all(&out_dir).expect("create locale directory");
        let mo = out_dir.join(format!("{DOMAIN}.mo"));
        let status = Command::new("msgfmt")
            .args(["--check", "-o"])
            .arg(&mo)
            .arg(&po)
            .status()
            .expect("run msgfmt");
        if !status.success() {
            panic!("msgfmt failed for {}", po.display());
        }
    }
}
