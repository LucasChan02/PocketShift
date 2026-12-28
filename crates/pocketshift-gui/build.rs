//! Embeds the application icon and version information in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/pocketshift.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../packaging/icons/pocketshift.ico");
        resource.set("ProductName", "PocketShift");
        resource.set("FileDescription", "PocketShift PSP media converter");
        if let Err(error) = resource.compile() {
            // A missing resource compiler only costs the icon.
            println!("cargo:warning=Windows resources not embedded: {error}");
        }
    }
}
