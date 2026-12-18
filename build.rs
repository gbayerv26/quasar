fn main() {
    #[cfg(windows)]
    {
        const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#;

        let make_res = || {
            let mut res = winresource::WindowsResource::new();
            if std::path::Path::new("assets/icons/icon.ico").exists() {
                res.set_icon("assets/icons/icon.ico");
            }
            res.set_manifest(MANIFEST);
            res
        };

        make_res()
            .compile_for("quasar")
            .expect("failed to compile Windows icon + requireAdministrator manifest for quasar");

        if std::env::var_os("CARGO_FEATURE_INSTALLER_EMBED").is_some() {
            make_res()
                .compile_for("quasar-setup")
                .expect("failed to compile Windows icon + requireAdministrator manifest for quasar-setup");

            let payload_src = std::env::var("QUASAR_PAYLOAD_PATH")
                .unwrap_or_else(|_| "target/release/quasar.exe".to_string());
            println!("cargo:rerun-if-changed={payload_src}");
            let raw = std::fs::read(&payload_src).unwrap_or_else(|e| {
                panic!("Build target/release/quasar.exe before building quasar-setup ({payload_src}): {e}")
            });
            let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
            let out_path = std::path::Path::new(&out_dir).join("quasar_payload.zlib");
            let out_file = std::fs::File::create(&out_path)
                .expect("failed to create compressed installer payload");
            let mut enc = flate2::write::ZlibEncoder::new(out_file, flate2::Compression::default());
            std::io::Write::write_all(&mut enc, &raw).expect("failed compressing quasar.exe");
            enc.finish().expect("failed finishing zlib stream");
        }
    }
}
