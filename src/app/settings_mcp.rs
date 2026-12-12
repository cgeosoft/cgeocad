//! The MCP server page of the Settings view: the switch and the guide to
//! connect MCP clients on this computer.

use super::*;

/// Operating system for client configuration paths and shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Os {
    Linux,
    Windows,
    Mac,
}

impl Os {
    pub(super) fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// Common MCP clients on a desktop computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum McpClient {
    #[default]
    ClaudeDesktop,
    ClaudeCode,
    Cursor,
    VsCode,
    Codex,
    GeminiCli,
    Other,
}

impl McpClient {
    pub(super) const ALL: [McpClient; 7] = [
        McpClient::ClaudeDesktop,
        McpClient::ClaudeCode,
        McpClient::Cursor,
        McpClient::VsCode,
        McpClient::Codex,
        McpClient::GeminiCli,
        McpClient::Other,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            McpClient::ClaudeDesktop => "Claude Desktop",
            McpClient::ClaudeCode => "Claude Code",
            McpClient::Cursor => "Cursor",
            McpClient::VsCode => "VS Code",
            McpClient::Codex => "Codex",
            McpClient::GeminiCli => "Gemini CLI",
            McpClient::Other => "Other client",
        }
    }
}

/// One numbered step of the connection guide, with an optional block to copy.
pub(super) struct GuideStep {
    pub text: String,
    pub code: Option<String>,
}

/// State of the MCP connection guide in the Settings view.
pub(super) struct McpGuide {
    pub client: McpClient,
    pub binary: String,
    /// Index of the step whose code was copied last on this client tab.
    pub copied: Option<usize>,
}

impl McpGuide {
    pub(super) fn new() -> McpGuide {
        McpGuide {
            client: McpClient::ClaudeDesktop,
            binary: mcp_binary(),
            copied: None,
        }
    }
}

/// Path to this CgeoCAD executable for client commands and configuration.
pub(super) fn mcp_binary() -> String {
    if let Ok(over) = std::env::var("CGEOCAD_MCP_BINARY") {
        let trimmed = over.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    std::env::current_exe()
        .ok()
        .map_or_else(|| "cgeocad".to_string(), |p| p.display().to_string())
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"cgeocad\"".to_string())
}

fn cli_arg(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

fn mcp_servers_json(binary: &str) -> String {
    format!(
        "{{\n  \"mcpServers\": {{\n    \"cgeocad\": {{\n      \"command\": {},\n      \"args\": [\"mcp\"]\n    }}\n  }}\n}}",
        json_string(binary)
    )
}

fn vscode_servers_json(binary: &str) -> String {
    format!(
        "{{\n  \"servers\": {{\n    \"cgeocad\": {{\n      \"type\": \"stdio\",\n      \"command\": {},\n      \"args\": [\"mcp\"]\n    }}\n  }}\n}}",
        json_string(binary)
    )
}

fn codex_toml(binary: &str) -> String {
    format!(
        "[mcp_servers.cgeocad]\ncommand = {}\nargs = [\"mcp\"]",
        json_string(binary)
    )
}

fn step(text: impl Into<String>, code: Option<String>) -> GuideStep {
    GuideStep {
        text: text.into(),
        code,
    }
}

/// Numbered steps to connect `client` on `os` to `binary`.
pub(super) fn steps_for(client: McpClient, os: Os, binary: &str) -> Vec<GuideStep> {
    match client {
        McpClient::ClaudeDesktop => {
            let path = match os {
                Os::Linux => "~/.config/Claude/claude_desktop_config.json",
                Os::Windows => "%APPDATA%\\Claude\\claude_desktop_config.json",
                Os::Mac => "~/Library/Application Support/Claude/claude_desktop_config.json",
            };
            vec![
                step(
                    "In Claude Desktop, open Settings > Developer > Edit Config, or open this configuration file:",
                    Some(path.to_string()),
                ),
                step(
                    "Add cgeocad to mcpServers and save the file:",
                    Some(mcp_servers_json(binary)),
                ),
                step("Start Claude Desktop again.", None),
            ]
        }
        McpClient::ClaudeCode => vec![
            step(
                "Run this command in a terminal. It adds CgeoCAD for all your folders:",
                Some(format!(
                    "claude mcp add --scope user cgeocad -- {} mcp",
                    cli_arg(binary)
                )),
            ),
            step(
                "Start a new Claude Code session, or run /mcp in Claude Code to check the connection.",
                None,
            ),
        ],
        McpClient::Cursor => {
            let path = match os {
                Os::Windows => "%USERPROFILE%\\.cursor\\mcp.json",
                Os::Linux | Os::Mac => "~/.cursor/mcp.json",
            };
            vec![
                step(
                    "In Cursor, open Cursor Settings > Tools & MCP and click Add Custom MCP, or open this file:",
                    Some(path.to_string()),
                ),
                step(
                    "Add cgeocad to mcpServers and save the file:",
                    Some(mcp_servers_json(binary)),
                ),
                step("Check Tools & MCP: the cgeocad switch must be on.", None),
            ]
        }
        McpClient::VsCode => {
            let path = match os {
                Os::Linux => "~/.config/Code/User/mcp.json",
                Os::Windows => "%APPDATA%\\Code\\User\\mcp.json",
                Os::Mac => "~/Library/Application Support/Code/User/mcp.json",
            };
            let key = match os {
                Os::Mac => "Cmd+Shift+P",
                Os::Linux | Os::Windows => "Ctrl+Shift+P",
            };
            vec![
                step(
                    format!(
                        "In VS Code, press {key} and run MCP: Open User Configuration, or open this file:"
                    ),
                    Some(path.to_string()),
                ),
                step(
                    "Add cgeocad to servers and save the file. VS Code uses the key servers, not mcpServers:",
                    Some(vscode_servers_json(binary)),
                ),
                step("Open Chat and select Agent mode.", None),
            ]
        }
        McpClient::Codex => {
            let path = match os {
                Os::Windows => "%USERPROFILE%\\.codex\\config.toml",
                Os::Linux | Os::Mac => "~/.codex/config.toml",
            };
            vec![
                step(
                    "Run this command in a terminal:",
                    Some(format!("codex mcp add cgeocad -- {} mcp", cli_arg(binary))),
                ),
                step(
                    format!("Or add this section to {path}:"),
                    Some(codex_toml(binary)),
                ),
                step(
                    "Start a new Codex session, or run codex mcp list to check the entry.",
                    None,
                ),
            ]
        }
        McpClient::GeminiCli => {
            let path = match os {
                Os::Windows => "%USERPROFILE%\\.gemini\\settings.json",
                Os::Linux | Os::Mac => "~/.gemini/settings.json",
            };
            vec![
                step(
                    "Run this command in a terminal. It adds CgeoCAD to your user settings:",
                    Some(format!(
                        "gemini mcp add --scope user cgeocad {} mcp",
                        cli_arg(binary)
                    )),
                ),
                step(
                    format!("Or add cgeocad to mcpServers in {path}:"),
                    Some(mcp_servers_json(binary)),
                ),
                step(
                    "Start Gemini CLI and run /mcp to check the connection.",
                    None,
                ),
            ]
        }
        McpClient::Other => vec![
            step(
                "In a client with fields for a local (stdio) MCP server, enter this command:",
                Some(binary.to_string()),
            ),
            step("Enter this argument:", Some("mcp".to_string())),
            step(
                "In a client that reads an mcpServers JSON file (such as Windsurf or Cline), add this entry:",
                Some(mcp_servers_json(binary)),
            ),
        ],
    }
}

/// The MCP server page: server switch, connection guide and usage tips.
pub(super) fn mcp_page(
    ui: &mut egui::Ui,
    edit: &mut AppSettings,
    running: bool,
    guide: &mut McpGuide,
) {
    ui::card(ui, |ui| super::settings_pages::mcp_settings(ui, edit, running));
    ui.add_space(8.0);
    ui::card(ui, |ui| connect_card(ui, edit.mcp, guide));
    ui.add_space(8.0);
    ui::card(ui, use_it_card);
}

fn connect_card(ui: &mut egui::Ui, enabled: bool, guide: &mut McpGuide) {
    ui::section(ui, "Connect a client");
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(ui::dim(
            "Select your AI tool and copy the command or the settings text. Tool calls go to this window.",
        ))
        .wrap(),
    );
    if !enabled {
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("Turn on Allow MCP clients above before you connect a tool.")
                    .size(12.5)
                    .color(ui::c().warning),
            )
            .wrap(),
        );
    }
    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
        ui.horizontal_wrapped(|ui| {
            for client in McpClient::ALL {
                let selected = guide.client == client;
                let button = if selected {
                    ui::primary(client.label())
                } else {
                    ui::secondary(client.label())
                };
                if ui.add(button).clicked() && !selected {
                    guide.client = client;
                    guide.copied = None;
                }
            }
        });
    });
    ui.add_space(10.0);
    let steps = steps_for(guide.client, Os::current(), &guide.binary);
    let last = steps.len().saturating_sub(1);
    for (i, s) in steps.iter().enumerate() {
        ui.add(egui::Label::new(format!("{}. {}", i + 1, s.text)).wrap());
        if let Some(code) = &s.code {
            ui.add_space(2.0);
            copy_box(ui, i, code, &mut guide.copied);
        }
        if i < last {
            ui.add_space(6.0);
        }
    }
}

fn copy_box(ui: &mut egui::Ui, index: usize, code: &str, copied: &mut Option<usize>) {
    egui::Frame::NONE
        .fill(ui::c().panel)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let done = *copied == Some(index);
                let label = if done { "Copied" } else { "Copy" };
                if ui
                    .add(ui::secondary(label))
                    .on_hover_text("Copy to clipboard")
                    .clicked()
                {
                    ui.ctx().copy_text(code.to_string());
                    *copied = Some(index);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(code).monospace().size(12.0))
                            .wrap()
                            .selectable(true),
                    );
                });
            });
        });
}

fn use_it_card(ui: &mut egui::Ui) {
    ui::section(ui, "Use it");
    ui.add_space(4.0);
    for text in [
        "Open a project or a .scad file in CgeoCAD, or ask the assistant to make a new model.",
        "Ask in normal words, for example: \"Set the width to 80 mm and export the plate as 3MF.\"",
        "Keep this window open and do not minimize it. A minimized window can wait until you restore it.",
    ] {
        bullet(ui, text);
    }
    ui.add_space(4.0);
    ui.hyperlink_to(
        "Documentation: AI assistant",
        super::docs::url("AI-assistant"),
    );
}

fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), egui::Sense::hover());
        let dot = egui::pos2(rect.left() + 3.0, rect.center().y);
        ui.painter().circle_filled(dot, 2.5, ui::ACCENT);
        ui.add(egui::Label::new(text).wrap());
    });
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/settings_mcp.rs"]
mod tests;
