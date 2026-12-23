use std::{env, fs, path::Path};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=tools");
    for tool in ["FishPointCatch", "FishPointCheck"] {
        let status = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", &format!(r"tools\{tool}\build.cmd")])
            .status()?;
        if !status.success() {
            return Err(std::io::Error::other(format!("Не удалось собрать {tool}")));
        }
        let name = tool.replace("FishPoint", "FishPoint-") + ".exe";
        fs::copy(
            Path::new("dist").join(&name),
            Path::new(&env::var_os("OUT_DIR").unwrap()).join(name),
        )?;
    }
    println!("cargo:rerun-if-changed=web");
    println!("cargo:rerun-if-changed=FishPoint.manifest");
    let mut files = Vec::new();
    for dir in ["web", "web/waterbodies"] {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                let name = entry
                    .path()
                    .strip_prefix("web")
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if !name.starts_with('.')
                    && matches!(
                        name.rsplit('.').next(),
                        Some("json" | "jpg" | "webp" | "ico")
                    )
                {
                    files.push(name);
                }
            }
        }
    }
    files.sort();
    let mut code = String::from("fn web(path:&str) -> Option<&'static [u8]> { match path {\n");
    for name in files {
        code += &format!(
            "{name:?} => Some(include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/web/\", {name:?}))),\n"
        );
    }
    code += "_ => None } }";
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("web.rs"),
        code,
    )?;

    winresource::WindowsResource::new()
        .set("ProductName", "FishPoint")
        .set("FileDescription", "FishPoint")
        .set("OriginalFilename", "FishPoint.exe")
        .set_icon("web/icon.ico")
        .set_manifest_file("FishPoint.manifest")
        .compile()
}
