use std::process::Command;

#[test]
fn asset_notices_survive_binary_only_installs_without_a_socket() {
    let empty = std::env::temp_dir().join(format!("con-notices-{}", std::process::id()));
    std::fs::create_dir(&empty).unwrap();
    for json_mode in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_con-cli"));
        cmd.current_dir(&empty)
            .args(["--socket", "missing.sock", "asset-notices"]);
        if json_mode {
            cmd.arg("--json");
        }
        let result = cmd.output().unwrap();
        assert!(result.status.success(), "{:?}", result.stderr);
        let body = String::from_utf8(result.stdout).unwrap();
        let structured =
            json_mode.then(|| serde_json::from_str::<serde_json::Value>(&body).unwrap());
        for (name, author, terms) in [
            (
                "Rust dependencies",
                "https://crates.io/crates/option-ext/0.2.0",
                "Mozilla Public License Version 2.0",
            ),
            (
                "Rust dependencies",
                "UNICODE LICENSE V3",
                "Community Data License Agreement",
            ),
            ("Ghostty", "Mitchell Hashimoto", "MIT License"),
            ("GPUI", "Zed Industries", "END OF TERMS AND CONDITIONS"),
            #[cfg(target_os = "macos")]
            ("Sparkle", "Andy Matuschak", "Permission is hereby granted"),
            ("OpenMono", "Anomaly", "SIL OPEN FONT LICENSE"),
            ("Ioskeley Mono", "Renzhi Li", "SIL OPEN FONT LICENSE"),
            (
                "Phosphor Icons",
                "2023 Phosphor Icons",
                "Permission is hereby granted",
            ),
            (
                "LobeHub Icons",
                "2023 LobeHub",
                "Permission is hereby granted",
            ),
            ("Magpie", "2026 yetone", "Permission is hereby granted"),
        ] {
            let text = structured
                .as_ref()
                .map_or(body.as_str(), |v| v[name].as_str().unwrap());
            assert!(
                body.contains(name) && text.contains(author) && text.contains(terms),
                "{name}"
            );
        }
    }
    std::fs::remove_dir(empty).unwrap();
}
