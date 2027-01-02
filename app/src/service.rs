//! The file that makes the computer itself start everything, also after it was switched on again. We only show it. Whoever wants it
//! puts it into its place.
use crate::screen::answer;
use std::path::Path;

/// `name`: of this app.
pub fn service(name: &str, settings: &Path) -> Result<(), String> {
    let own = std::env::current_exe().map_err(|e| format!("our own program is not found: {}", e.kind()))?;
    let settings = std::path::absolute(settings).map_err(|e| e.kind().to_string())?;
    let folder = settings.parent().unwrap_or(Path::new("/"));
    let [own, settings, folder] = [&own, &settings, folder].map(|path| path.to_str().map(str::to_owned));
    let (Some(own), Some(settings), Some(folder)) = (own, settings, folder) else { return Err("a path that is no text cannot stand in this file".into()) };
    let text = if cfg!(target_os = "macos") { launchd(name, &own, &settings, &folder)? } else { systemd(name, &own, &settings, &folder)? };
    answer(text)
}
fn systemd(name: &str, own: &str, settings: &str, folder: &str) -> Result<String, String> {
    // In this file a percent sign and a dollar mean something else, unless there are two of them.
    let quoted = |path: &str| {
        let text = path.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%").replace('$', "$$");
        (!text.contains(char::is_control)).then(|| format!("\"{text}\"")).ok_or_else(strange)
    };
    let plain = |path: &str| (!path.contains(char::is_control)).then(|| path.replace('%', "%%")).ok_or_else(strange);
    Ok(format!(
        "# /etc/systemd/system/{name}.service\n\
         # Put it there, write the name of an ordinary user in it, and then:\n\
         #   systemctl daemon-reload\n\
         #   systemctl enable --now {name}\n\
         # To take it away: systemctl disable --now {name}\n\
         [Unit]\n\
         Description={name}, between the collecting scripts and their database\n\
         Wants=network-online.target\n\
         After=network-online.target\n\n\
         [Service]\n\
         User=WRITE-A-USER-HERE\n\
         WorkingDirectory={}\n\
         ExecStart={} up {}\n\
         Restart=always\n\
         RestartSec=1\n\
         TimeoutStopSec=40\n\n\
         [Install]\n\
         WantedBy=multi-user.target",
        plain(folder)?, quoted(own)?, quoted(settings)?
    ))
}
fn launchd(name: &str, own: &str, settings: &str, folder: &str) -> Result<String, String> {
    let plain = |path: &str| (!path.contains(char::is_control)).then(|| path.replace('&', "&amp;").replace('<', "&lt;")).ok_or_else(strange);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <!-- ~/Library/LaunchAgents/{name}.plist. Put it there, and then: launchctl load -w ~/Library/LaunchAgents/{name}.plist\n\
              To take it away: launchctl unload -w ~/Library/LaunchAgents/{name}.plist -->\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>{name}</string>\n\
         <key>ProgramArguments</key><array><string>{}</string><string>up</string><string>{}</string></array>\n\
         <key>WorkingDirectory</key><string>{}</string>\n\
         <key>RunAtLoad</key><true/>\n\
         <key>KeepAlive</key><true/>\n\
         </dict></plist>",
        plain(own)?, plain(settings)?, plain(folder)?
    ))
}
fn strange() -> String {
    "a path with such signs cannot stand in this file".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_what_it_is_in_both_files() {
        let text = systemd("x", "/a b/x", "/a\"$b/50%/s.json", "/a b").unwrap();
        assert!(text.contains("\nExecStart=\"/a b/x\" up \"/a\\\"$$b/50%%/s.json\"\n") && text.contains("\nWorkingDirectory=/a b\n"), "{text}");
        assert!(launchd("x", "/a&b", "/<x", "/").unwrap().contains("<string>/a&amp;b</string><string>up</string><string>/&lt;x</string>"));
        assert!(systemd("x", "/a\nUser=root", "/", "/").is_err() && launchd("x", "/", "/a\0", "/").is_err());
    }
}
