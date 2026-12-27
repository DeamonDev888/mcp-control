//! Résolution des commandes et outils système par chemin absolu.

use super::*;

pub(super) fn resolve_windows_cmd(program: &str) -> String {
    #[cfg(windows)]
    {
        // Windows : CreateProcess ne résout que les .exe — npx/uvx peuvent être
        // des .cmd/.bat/.exe. On nettoie guillemets et espaces sur chaque entrée PATH.
        let p = std::path::Path::new(program);
        if p.extension().is_none() {
            if program.contains('\\') || program.contains('/') {
                for ext in ["exe", "cmd", "bat"] {
                    let cand = std::path::PathBuf::from(format!("{program}.{ext}"));
                    if cand.exists() {
                        return cand.to_string_lossy().to_string();
                    }
                }
            } else {
                let path_var = std::env::var("PATH").unwrap_or_default();
                for raw_dir in path_var.split(';') {
                    let dir = raw_dir.trim().trim_matches('"').trim();
                    if dir.is_empty() {
                        continue;
                    }
                    for ext in ["exe", "cmd", "bat"] {
                        let cand = std::path::Path::new(dir).join(format!("{program}.{ext}"));
                        if cand.exists() {
                            return cand.to_string_lossy().to_string();
                        }
                    }
                }
            }
        }
        program.to_string()
    }
    #[cfg(not(windows))]
    {
        program.to_string()
    }
}

/// Si `dir` contient `node.exe` et `node_modules/npm/bin/npx-cli.js`,
/// renvoie `(node_exe, npx_cli_js)` pour contourner `cmd.exe` / `npx.cmd`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn resolve_npx_in_dir(dir: &std::path::Path) -> Option<(String, String)> {
    let npx_cli = dir
        .join("node_modules")
        .join("npm")
        .join("bin")
        .join("npx-cli.js");
    if !npx_cli.is_file() {
        return None;
    }
    let local_node = dir.join("node.exe");
    let node_exe = if local_node.is_file() {
        local_node.to_string_lossy().to_string()
    } else {
        let on_path = resolve_windows_cmd("node");
        if std::path::Path::new(&on_path).is_file() {
            on_path
        } else {
            return None;
        }
    };
    Some((node_exe, npx_cli.to_string_lossy().to_string()))
}

/// Résout la commande réelle à spawner pour un serveur stdio :
/// sous Windows, contourne `npx.cmd` (`cmd.exe`) en lançant `node.exe`
/// directement sur `npx-cli.js` dès que possible.
pub(crate) fn resolve_stdio_command(program: &str, args: &[String]) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let resolved = resolve_windows_cmd(program);
        let p = std::path::Path::new(&resolved);
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if stem == "npx" && matches!(ext.as_str(), "cmd" | "bat") {
            if let Some(parent) = p.parent() {
                if let Some((node_exe, npx_cli)) = resolve_npx_in_dir(parent) {
                    let mut full_args = Vec::with_capacity(args.len() + 1);
                    full_args.push(npx_cli);
                    full_args.extend(args.iter().cloned());
                    return (node_exe, full_args);
                }
            }
        }
        (resolved, args.to_vec())
    }
    #[cfg(not(windows))]
    {
        let _ = (resolve_windows_cmd,);
        (program.to_string(), args.to_vec())
    }
}

/// Applique CREATE_NO_WINDOW : aucune fenêtre console ne s'ouvre, même quand le
/// parent est une app GUI (Tauri). À utiliser pour TOUT process console lancé par l'app.
pub fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

// ---------- outils système par chemin ABSOLU (lot S4, point 5) ----------

/// Chemin absolu d'un outil système Windows : un `netstat.exe` (ou `reg.exe`,
/// `taskkill.exe`…) déposé dans le dossier courant ne peut plus être pris à la
/// place de l'outil du système, quel que soit le PATH ou le cwd de l'app.
/// Hors Windows, les outils (`ss`, `lsof`, `kill`, `ip`…) restent résolus par
/// le PATH : la convention y est `/usr/bin` ou `/bin`, sans dossier courant.
pub fn system_tool(name: &str) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let root = std::path::PathBuf::from(root);
        match name {
            // PowerShell 5.1 n'est pas à la racine de System32
            "powershell" => root
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe"),
            // explorer.exe vit à la racine de %SystemRoot%, pas dans System32
            "explorer" => root.join("explorer.exe"),
            // OpenSSH Windows vit dans System32\OpenSSH (repli PATH si absent)
            "ssh" => {
                let p = root.join("System32").join("OpenSSH").join("ssh.exe");
                if p.exists() {
                    p
                } else {
                    std::path::PathBuf::from("ssh")
                }
            }
            other => root.join("System32").join(format!("{other}.exe")),
        }
    }
    #[cfg(not(windows))]
    {
        std::path::PathBuf::from(name)
    }
}

/// `Command` sur un outil système, chemin absolu sous Windows (voir
/// [`system_tool`]) et `CREATE_NO_WINDOW` appliqué automatiquement pour qu'aucune
/// fenêtre console ne s'ouvre depuis l'app GUI (Tauri). Tous les appels hors tests
/// passent par ici.
pub fn system_command(name: &str) -> Command {
    let mut cmd = Command::new(system_tool(name));
    hidden(&mut cmd);
    cmd
}
