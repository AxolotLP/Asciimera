fn main() {
    println!("cargo::rerun-if-changed=assets/asciimera.ico");
    // Icon and version shown by Windows
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/asciimera.ico")
        .set("FileDescription", "Asciimera")
        .set("ProductName", "Asciimera")
        .set("LegalCopyright", "AxolotLP")
        .compile()
        .expect("the resources are valid");
}
