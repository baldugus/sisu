//! No Windows, embute o ícone e a versão no executável. O manifesto (DPI por
//! monitor) já vem do GPUI. Nos outros sistemas não faz nada.

fn main() {
    println!("cargo:rerun-if-changed=../../build/windows/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../build/windows/icon.ico")
            .set("ProductName", "SISU")
            .set("FileDescription", "SISU")
            .set("CompanyName", "sisu");
        res.compile()
            .expect("falha ao embutir os recursos do Windows");
    }
}
