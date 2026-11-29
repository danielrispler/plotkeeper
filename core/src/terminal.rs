//! The terminal a session runs in (spec #873, "Recording the terminal"): what the hook read from the agent's
//! environment as `studio_terminal`, and the name of the app it is, which the page's Jump is named for.

use serde::{Deserialize, Serialize};

/// A session's terminal: the host app's bundle id (`__CFBundleIdentifier`), the terminal's own name (`TERM_PROGRAM`)
/// and Herdr's id of the terminal (`HC_TERMINAL_ID`), each as the hook found it, and `app`, the app's display name from
/// `app`'s table, which the core sets; `None` for an app it does not know, which the page offers no jump to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    pub bundle: Option<String>,
    pub program: Option<String>,
    pub herdr: Option<String>,
    pub app: Option<String>,
}

impl Terminal {
    /// The terminal a line recorded, with its `app` from the table, whatever the line said of it.
    pub(crate) fn named(self) -> Self {
        let app = app(self.bundle.as_deref(), self.program.as_deref()).map(Into::into);
        Terminal { app, ..self }
    }
}

/// The JetBrains IDEs by the name after `com.jetbrains.` in their bundle id, an EAP build's `-EAP` left off. The same IDEs
/// as the server's editors (`switchboard.rs`, `TOOLS`), so a session's IDE can open its files.
// shortcut: the ids are JetBrains' published ones, none seen on Daniel's machine; an IDE not listed names no app.
const JETBRAINS: [(&str, &str); 13] = [
    ("intellij", "IntelliJ IDEA"),
    ("intellij.ce", "IntelliJ IDEA CE"),
    ("pycharm", "PyCharm"),
    ("pycharm.ce", "PyCharm CE"),
    ("WebStorm", "WebStorm"),
    ("goland", "GoLand"),
    ("CLion", "CLion"),
    ("PhpStorm", "PhpStorm"),
    ("rubymine", "RubyMine"),
    ("rider", "Rider"),
    ("datagrip", "DataGrip"),
    ("rustrover", "RustRover"),
    ("dataspell", "DataSpell"),
];

/// The app's display name: by `bundle` when there is one, since Herdr.app's terminals say `ghostty` and VS Code's and
/// Cursor's both say `vscode`; else by `program`, as in an SSH session or on Linux. Any other value names none.
fn app(bundle: Option<&str>, program: Option<&str>) -> Option<&'static str> {
    if let Some(bundle) = bundle {
        let named = match bundle {
            "dev.herdr.app" => "Herdr",
            "com.mitchellh.ghostty" => "Ghostty",
            "com.googlecode.iterm2" => "iTerm",
            "com.apple.Terminal" => "Terminal",
            "com.microsoft.VSCode" => "VS Code",
            "com.todesktop.230313mzl4w4u92" => "Cursor",
            "dev.zed.Zed" => "Zed",
            _ => {
                let ide = bundle.strip_prefix("com.jetbrains.")?;
                let ide = ide.strip_suffix("-EAP").unwrap_or(ide);
                return JETBRAINS
                    .iter()
                    .find(|(id, _)| *id == ide)
                    .map(|(_, name)| *name);
            }
        };
        return Some(named);
    }
    match program? {
        "ghostty" => Some("Ghostty"),
        "iTerm.app" => Some("iTerm"),
        "Apple_Terminal" => Some("Terminal"),
        _ => None,
    }
}
