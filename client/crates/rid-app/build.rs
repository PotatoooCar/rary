fn main() {
    println!("cargo:rerun-if-changed=admin.manifest");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let rc = std::path::Path::new(&out_dir).join("rid-app-manifest.rc");
        let res = std::path::Path::new(&out_dir).join("rid-app-manifest.res");
        // build.rs 的工作目录就是 crate 根，windres 继承同一目录：相对路径最稳。
        let rc_content = String::from("1 24 \"admin.manifest\"\n1 ICON \"icons/icon.ico\"\n");
        std::fs::write(&rc, &rc_content).expect("write rc");

        // 候选 windres 路径：PATH 里的 + 本机已知的 MinGW 工具链。
        let mut candidates: Vec<std::path::PathBuf> = vec![
            std::path::PathBuf::from(r"D:\Dev-Cpp\TDM-GCC-64\bin\windres.exe"),
            std::path::PathBuf::from(r"C:\MinGW\bin\windres.exe"),
            std::path::PathBuf::from(r"C:\msys64\mingw64\bin\windres.exe"),
        ];
        candidates.push(std::path::PathBuf::from("windres"));

        for exe in candidates {
            match std::process::Command::new(&exe)
                .arg(&rc)
                .arg("-o")
                .arg(&res)
                .status()
            {
                Ok(s) if s.success() && res.exists() => {
                    println!("cargo:rustc-link-arg={}", res.display());
                    return;
                }
                Ok(s) => println!("cargo:warning=windres ({}) exited with {}", exe.display(), s),
                Err(e) => println!("cargo:warning=windres ({}) spawn failed: {}", exe.display(), e),
            }
        }
        println!("cargo:warning=windres not found; admin manifest not embedded (run as administrator manually)");
    }
}
