//! Compresses the staged package, named by `PORTABLESHIFT_PAYLOAD`, into the
//! program. Without it the program builds empty.

fn main() {
    println!("cargo:rerun-if-env-changed=PORTABLESHIFT_PAYLOAD");
    #[cfg(windows)]
    windows::build();
}

#[cfg(windows)]
mod windows {
    use std::env;
    use std::fmt::Write as _;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;

    /// The command-line program needs a console, which this one lacks.
    const LEFT_OUT: [&str; 2] = ["portableshift-cli.exe", "README.md"];

    pub fn build() {
        let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by Cargo"));
        let mut names = Vec::new();
        let stage = env::var_os("PORTABLESHIFT_PAYLOAD").map(PathBuf::from);
        if let Some(stage) = &stage {
            list(stage, "", &mut names);
        }
        names.retain(|name| !LEFT_OUT.contains(&name.as_str()));
        names.sort();

        // The strongest level takes a while, so one thread for each file.
        thread::scope(|scope| {
            for (number, name) in names.iter().enumerate() {
                let source = stage.as_ref().expect("names come from it").join(name);
                let target = out.join(format!("{number}.zst"));
                println!("cargo:rerun-if-changed={}", source.display());
                scope.spawn(move || {
                    let data = fs::read(&source).expect("payload file is readable");
                    let packed = zstd::encode_all(&data[..], 19).expect("compression");
                    fs::write(target, packed).expect("OUT_DIR is writable");
                });
            }
        });

        let mut table = String::from("static FILES: &[(&str, &[u8])] = &[\n");
        for (number, name) in names.iter().enumerate() {
            writeln!(
                table,
                "    ({name:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{number}.zst\"))),"
            )
            .expect("writing to a string");
        }
        table.push_str("];\n");
        fs::write(out.join("files.rs"), table).expect("OUT_DIR is writable");

        println!("cargo:rerun-if-changed=../../packaging/icons/portableshift.ico");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../packaging/icons/portableshift.ico");
        resource.set("ProductName", "PortableShift");
        resource.set("FileDescription", "PortableShift PSP media converter");
        if let Err(error) = resource.compile() {
            // A missing resource compiler only costs the icon.
            println!("cargo:warning=Windows resources not embedded: {error}");
        }
    }

    /// The files under `folder`, as paths with `/` below the first folder.
    fn list(folder: &Path, prefix: &str, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).expect("payload folder is readable") {
            let entry = entry.expect("payload folder is readable");
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                list(&entry.path(), &format!("{name}/"), names);
            } else {
                names.push(name);
            }
        }
    }
}
