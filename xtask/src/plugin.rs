//! The plugin for Codex and Antigravity in `plugins/totalfloat/`, and the
//! marketplace file Codex reads, `.agents/plugins/marketplace.json`.
//!
//! A plugin installs from git, so its version is committed. These tests
//! fail when it differs from the workspace's version, which the release
//! bumps (docs/RELEASING.md), or when its two server files start different
//! commands.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The plugin's folder.
fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugins")
        .join("totalfloat")
}

#[allow(clippy::unwrap_used, reason = "test code")]
fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_plugin_s_version_is_the_workspace_s() {
    let manifest = json(&folder().join("plugin.json"));
    assert_eq!(
        manifest["version"],
        env!("CARGO_PKG_VERSION"),
        "plugins/totalfloat/plugin.json has another version than the root Cargo.toml"
    );
    assert_eq!(manifest["name"], "totalfloat");
}

/// `mcp.json` is the Agent Plugins file and `mcp_config.json` the one
/// Antigravity reads until it turns that format on; both start the
/// `totalfloat` already installed.
#[test]
fn both_server_files_start_the_same_command() {
    let start = |file: &str| {
        let server = &json(&folder().join(file))["mcpServers"]["totalfloat"];
        (server["command"].clone(), server["args"].clone())
    };
    let shared = start("mcp.json");
    assert_eq!(shared, start("mcp_config.json"));
    assert_eq!(shared.0, "totalfloat");
    assert_eq!(shared.1, serde_json::json!(["mcp"]));
    assert_eq!(
        json(&folder().join("mcp.json"))["mcpServers"]["totalfloat"]["type"],
        "stdio"
    );
}

/// The marketplace lists the plugin by the folder it's in.
#[test]
fn the_marketplace_lists_the_plugin() {
    let root = folder().join("..").join("..");
    let marketplace = json(
        &root
            .join(".agents")
            .join("plugins")
            .join("marketplace.json"),
    );
    let entry = &marketplace["plugins"][0];
    assert_eq!(entry["name"], "totalfloat");
    assert_eq!(entry["source"]["path"], "./plugins/totalfloat");
    assert!(root.join("plugins/totalfloat/plugin.json").is_file());
}
