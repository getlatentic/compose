//! Keeps the user's connectors out of note chats.
//!
//! Claude and Codex load every MCP server, app and plugin of the user's own
//! setup (mail, calendars, browsers, shops). A chat about notes gets none of
//! them, only the tools Compose serves it.

use std::path::PathBuf;

use harness::{CLAUDE_HARNESS_ID, CODEX_HARNESS_ID};

/// Codex's built-in sources of tools that reach outside the workspace.
const CODEX_FEATURES: [&str; 5] = ["apps", "plugins", "computer_use", "browser_use", "in_app_browser"];

/// Add the flags that keep a run to Compose's tools. `codex_config` is the text
/// of the user's Codex `config.toml`, empty when there is none.
pub fn hide(harness_id: &str, codex_config: &str, extra_args: &mut Vec<String>) {
    if harness_id == CLAUDE_HARNESS_ID {
        extra_args.push("--strict-mcp-config".to_owned());
    } else if harness_id == CODEX_HARNESS_ID {
        for feature in CODEX_FEATURES {
            extra_args.extend(["-c".to_owned(), format!("features.{feature}=false")]);
        }
        match server_names(codex_config) {
            Some(names) => {
                for name in names {
                    extra_args.extend(["-c".to_owned(), format!("mcp_servers.{name}.enabled=false")]);
                }
            }
            // A server that cannot be switched off by name stays out only if
            // the whole file does.
            None => extra_args.push("--ignore-user-config".to_owned()),
        }
    }
}

/// The user's Codex configuration, from `$CODEX_HOME` or `~/.codex`.
pub fn codex_config() -> String {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")));
    home.and_then(|dir| std::fs::read_to_string(dir.join("config.toml")).ok()).unwrap_or_default()
}

/// The MCP servers `config` defines, or `None` when it cannot be read or one of
/// them has a name a `-c` dotted path cannot carry.
fn server_names(config: &str) -> Option<Vec<String>> {
    let table = config.parse::<toml::Table>().ok()?;
    let Some(servers) = table.get("mcp_servers") else {
        return Some(Vec::new());
    };
    let plain = |name: &String| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    servers.as_table()?.keys().map(|name| plain(name).then(|| name.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden(harness: &str, config: &str) -> Vec<String> {
        let mut args = vec!["--verbose".to_owned()];
        hide(harness, config, &mut args);
        args
    }

    #[test]
    fn claude_takes_servers_only_from_the_host() {
        assert_eq!(hidden(CLAUDE_HARNESS_ID, ""), ["--verbose", "--strict-mcp-config"]);
    }

    #[test]
    fn codex_loses_its_apps_plugins_and_every_configured_server() {
        let config = "model = \"m\"\n[mcp_servers.fetch]\ncommand = \"f\"\n\
            [mcp_servers.computer-use.tools.click]\napproval_mode = \"approve\"\n";
        let args = hidden(CODEX_HARNESS_ID, config).join(" ");
        for feature in ["apps", "plugins", "computer_use", "browser_use", "in_app_browser"] {
            assert!(args.contains(&format!("-c features.{feature}=false")), "{args}");
        }
        assert!(args.contains("-c mcp_servers.fetch.enabled=false"), "{args}");
        assert!(args.contains("-c mcp_servers.computer-use.enabled=false"), "{args}");
        assert!(!args.contains("--ignore-user-config"), "{args}");
    }

    #[test]
    fn a_codex_config_that_cannot_be_named_server_by_server_is_left_out_whole() {
        let odd = "[mcp_servers.\"my.server\"]\ncommand = \"f\"\n";
        for config in [odd, "not [ toml"] {
            let args = hidden(CODEX_HARNESS_ID, config);
            assert!(args.contains(&"--ignore-user-config".to_owned()), "{args:?}");
            assert!(!args.join(" ").contains("mcp_servers"), "{args:?}");
        }
    }

    #[test]
    fn other_agents_keep_their_flags() {
        assert_eq!(hidden("bob", ""), ["--verbose"]);
    }
}
