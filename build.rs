fn main() {
    for (name, default) in [("TYPEPORT_VERSION", "dev"), ("TYPEPORT_REVISION", "local")] {
        println!("cargo:rerun-if-env-changed={name}");
        println!(
            "cargo:rustc-env={name}={}",
            std::env::var(name).unwrap_or(default.into())
        );
    }
    println!("cargo:rerun-if-changed=web/dist");
}
