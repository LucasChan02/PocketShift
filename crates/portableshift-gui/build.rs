//! Embeds the application icon and version information in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/portableshift.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../packaging/icons/portableshift.ico");
        resource.set("ProductName", "PortableShift");
        resource.set("FileDescription", "PortableShift PSP media converter");
        if let Err(error) = resource.compile() {
            // A missing resource compiler only costs the icon.
            println!("cargo:warning=Windows resources not embedded: {error}");
        }
    }
}
