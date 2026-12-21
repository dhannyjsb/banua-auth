fn main() {
    // The OAuth client file downloaded from Google Cloud. Not committed.
    println!("cargo:rerun-if-changed=google_client.json");
    if let Ok(text) = std::fs::read_to_string("google_client.json") {
        let json: serde_json::Value =
            serde_json::from_str(&text).expect("google_client.json is not JSON");
        for (name, field) in [
            ("GOOGLE_CLIENT_ID", "client_id"),
            ("GOOGLE_CLIENT_SECRET", "client_secret"),
        ] {
            let value = json["installed"][field]
                .as_str()
                .expect("google_client.json must be a Desktop app client");
            println!("cargo:rustc-env={name}={value}");
        }
    }
    // Optional telemetry server: {"url": "https://...", "key": "..."}. Not committed.
    println!("cargo:rerun-if-changed=telemetry.json");
    if let Ok(text) = std::fs::read_to_string("telemetry.json") {
        let json: serde_json::Value =
            serde_json::from_str(&text).expect("telemetry.json is not JSON");
        for (name, field) in [
            ("BANUA_TELEMETRY_URL", "url"),
            ("BANUA_TELEMETRY_KEY", "key"),
        ] {
            let value = json[field]
                .as_str()
                .expect("telemetry.json needs url and key");
            println!("cargo:rustc-env={name}={value}");
        }
    }
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("UI compile failed");
    winresource::WindowsResource::new()
        .set_icon("icons/icon.ico")
        .compile()
        .expect("Windows resources failed");
}
