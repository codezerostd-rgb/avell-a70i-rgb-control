fn main() {
    let name = "Avell A70i RGB Control";
    winresource::WindowsResource::new()
        .set("ProductName", name)
        .set("FileDescription", name)
        .set("CompanyName", "Renato Andrade")
        .set("LegalCopyright", "Copyright © Renato Andrade")
        .set("OriginalFilename", "Avell A70i RGB Control.exe")
        .set_icon("icons/app.ico")
        .compile()
        .unwrap();
}
