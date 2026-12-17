//! No Windows, embute o ícone, o manifesto (DPI por monitor) e a versão no
//! executável. Nos outros sistemas não faz nada.

fn main() {
    println!("cargo:rerun-if-changed=../../build/windows/icon.ico");
    println!("cargo:rerun-if-changed=../../build/windows/sisu.exe.manifest");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../build/windows/icon.ico")
            .set_manifest_file("../../build/windows/sisu.exe.manifest")
            .set("ProductName", "SISU")
            .set("FileDescription", "SISU")
            .set("CompanyName", "sisu");
        res.compile()
            .expect("falha ao embutir os recursos do Windows");
    }
}
