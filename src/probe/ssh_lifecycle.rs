//! Environnement distant : inspection, installation et cycle de vie du CLI.

use super::*;

/// Informations relevées sur une machine SSH distante lors du premier contact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEnvInfo {
    pub os: String,
    pub arch: String,
    pub cli_path: Option<String>,
    pub cli_version: Option<String>,
    pub cli_running: bool,
    pub cli_port: Option<u16>,
    pub cli_config_dir: Option<String>,
    pub mcp_proc_count: Option<u32>,
    pub swarm_proc_count: Option<u32>,
    pub systemd_active: Option<bool>,
}

pub(super) fn normalize_remote_os(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    if low.contains("linux") {
        "linux".to_string()
    } else if low.contains("darwin") || low.contains("macos") {
        "macos".to_string()
    } else if low.contains("win") {
        "windows".to_string()
    } else {
        low
    }
}

pub(super) fn normalize_remote_arch(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    match low.as_str() {
        "amd64" | "x86_64" | "x64" => "x86_64".to_string(),
        "arm64" | "aarch64" => "aarch64".to_string(),
        other => other.to_string(),
    }
}

/// Parse la sortie structurée de [`ssh_inspect_remote`].
pub fn parse_remote_env_output(stdout: &str) -> Result<RemoteEnvInfo, String> {
    if !stdout.contains("__MCC_OK__") {
        return Err("réponse d'inspection SSH invalide".to_string());
    }
    let mut os = String::new();
    let mut arch = String::new();
    let mut cli_path = None;
    let mut cli_version = None;
    let mut cli_port = None;
    let mut cli_config_dir = None;
    let mut hello_raw = None;
    let mut mcp_proc_count = None;
    let mut swarm_proc_count = None;
    let mut systemd_active = None;
    for line in stdout.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("OS=") {
            if !v.trim().is_empty() {
                os = normalize_remote_os(v);
            }
        } else if let Some(v) = l.strip_prefix("ARCH=") {
            if !v.trim().is_empty() {
                arch = normalize_remote_arch(v);
            }
        } else if let Some(v) = l.strip_prefix("CLI=") {
            let t = v.trim();
            if !t.is_empty() {
                cli_path = Some(t.to_string());
            }
        } else if let Some(v) = l.strip_prefix("CFGDIR=") {
            let t = v.trim();
            if !t.is_empty() {
                cli_config_dir = Some(t.to_string());
            }
        } else if let Some(v) = l.strip_prefix("VER=") {
            let t = v.trim();
            if !t.is_empty() {
                cli_version = Some(t.to_string());
            }
        } else if let Some(v) = l.strip_prefix("PORT=") {
            if let Ok(p) = v.trim().parse::<u16>() {
                if p > 0 {
                    cli_port = Some(p);
                }
            }
        } else if let Some(v) = l.strip_prefix("HELLO=") {
            let t = v.trim();
            if !t.is_empty() {
                hello_raw = Some(t.to_string());
            }
        } else if let Some(v) = l.strip_prefix("MCP_PROCS=") {
            if let Ok(n) = v.trim().parse::<u32>() {
                mcp_proc_count = Some(n);
            }
        } else if let Some(v) = l.strip_prefix("SWARM_PROCS=") {
            if let Ok(n) = v.trim().parse::<u32>() {
                swarm_proc_count = Some(n);
            }
        } else if let Some(v) = l.strip_prefix("SYSTEMD=") {
            match v.trim().to_ascii_lowercase().as_str() {
                "1" | "active" | "true" => systemd_active = Some(true),
                "0" | "inactive" | "false" => systemd_active = Some(false),
                _ => {}
            }
        }
    }
    if os.is_empty() {
        return Err("OS distant indéterminable".to_string());
    }
    if arch.is_empty() {
        arch = "unknown".to_string();
    }
    if cli_version.is_none() {
        if let Some(ref h) = hello_raw {
            if let Ok(v) = serde_json::from_str::<Value>(h) {
                cli_version = v
                    .get("version")
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
            }
        }
    }
    let cli_running = cli_port.is_some();
    Ok(RemoteEnvInfo {
        os,
        arch,
        cli_path,
        cli_version,
        cli_running,
        cli_port,
        cli_config_dir,
        mcp_proc_count,
        swarm_proc_count,
        systemd_active,
    })
}

/// Inspecte la machine distante en une connexion SSH : OS, arch, présence du
/// binaire `mcp-control`, dossier de config, port actif, compteurs de processus
/// et statut éventuel du service systemd.
pub fn ssh_inspect_remote(
    target: &SshTarget<'_>,
    connect_timeout: u64,
) -> Result<RemoteEnvInfo, String> {
    let posix_cmd = "echo __MCC_OK__; \
        if command -v uname >/dev/null 2>&1; then echo OS=$(uname -s); echo ARCH=$(uname -m); fi; \
        CLI=''; \
        for cand in \"$(command -v mcp-control 2>/dev/null || true)\" \"$HOME/.local/share/mcp-control/mcp-control\" \"$HOME/.local/bin/mcp-control\" \"$HOME/.cargo/bin/mcp-control\" /usr/local/bin/mcp-control; do \
          if [ -n \"$cand\" ] && [ -x \"$cand\" ] && [ ! -d \"$cand\" ]; then CLI=\"$cand\"; break; fi; \
        done; \
        echo \"CLI=$CLI\"; \
        CFGDIR=''; \
        if [ -n \"$CLI\" ]; then \
          REAL=$(readlink -f \"$CLI\" 2>/dev/null || readlink \"$CLI\" 2>/dev/null || echo \"$CLI\"); \
          case \"$REAL\" in /*) ;; *) REAL=\"$(dirname \"$CLI\")/$REAL\" ;; esac; \
          CFGDIR=$(dirname \"$REAL\"); \
        fi; \
        if [ -z \"$CFGDIR\" ] && [ -f \"$HOME/.local/share/mcp-control/config.json\" ]; then CFGDIR=\"$HOME/.local/share/mcp-control\"; fi; \
        echo \"CFGDIR=$CFGDIR\"; \
        CAND_PORTS=''; \
        for cf in \"$HOME/.config/mcp-control/config.json\" \"$CFGDIR/config.json\"; do \
          if [ -f \"$cf\" ]; then \
            UP=$(grep -oE '\"ui_port\"[[:space:]]*:[[:space:]]*[0-9]+' \"$cf\" 2>/dev/null | head -n 1 | grep -oE '[0-9]+' || true); \
            if [ -n \"$UP\" ]; then CAND_PORTS=\"$CAND_PORTS $UP\"; fi; \
          fi; \
        done; \
        if command -v ss >/dev/null 2>&1; then \
          LP=$(ss -tlnp 2>/dev/null | awk '/mcp-control/{for(i=1;i<=NF;i++) if($i~/:[0-9]+$/){sub(/.*:/,\"\",$i); print $i}}' | tr '\\n' ' '); \
          CAND_PORTS=\"$CAND_PORTS $LP\"; \
        fi; \
        CAND_PORTS=\"$CAND_PORTS 5090 5091 5092 5093 5094 5095 5096 5097 5098 5099\"; \
        RUN_PORT=''; HELLO=''; SEEN=' '; \
        for port in $CAND_PORTS; do \
          case \"$SEEN\" in *\" $port \"*) continue;; esac; SEEN=\"$SEEN$port \"; \
          H=''; \
          if command -v curl >/dev/null 2>&1; then H=$(curl -fsS -m 2 \"http://127.0.0.1:$port/api/hello\" 2>/dev/null || true); \
          elif command -v wget >/dev/null 2>&1; then H=$(wget -qO- -T 2 \"http://127.0.0.1:$port/api/hello\" 2>/dev/null || true); fi; \
          if [ -n \"$H\" ] && printf '%s' \"$H\" | grep -q '\"mcp-control\"'; then RUN_PORT=\"$port\"; HELLO=\"$H\"; break; fi; \
        done; \
        echo \"PORT=$RUN_PORT\"; echo \"HELLO=$HELLO\"; \
        MCP_PROCS=''; SWARM_PROCS=''; \
        if command -v pgrep >/dev/null 2>&1; then \
          MCP_PROCS=$(pgrep -x mcp-control 2>/dev/null | wc -l | tr -d ' '); \
          SWARM_PROCS=$(pgrep -x swarm-control 2>/dev/null | wc -l | tr -d ' '); \
        fi; \
        SYSTEMD=''; \
        if command -v systemctl >/dev/null 2>&1; then \
          if systemctl --user is-active --quiet mcp-control 2>/dev/null || systemctl is-active --quiet mcp-control 2>/dev/null; then SYSTEMD=1; \
          elif systemctl --user list-unit-files mcp-control.service 2>/dev/null | grep -q mcp-control || systemctl list-unit-files mcp-control.service 2>/dev/null | grep -q mcp-control; then SYSTEMD=0; fi; \
        fi; \
        echo \"MCP_PROCS=$MCP_PROCS\"; echo \"SWARM_PROCS=$SWARM_PROCS\"; echo \"SYSTEMD=$SYSTEMD\"";

    match ssh_exec_target(target, posix_cmd, connect_timeout) {
        Ok(out) if out.contains("__MCC_OK__") && out.contains("OS=") => {
            return parse_remote_env_output(&out);
        }
        Ok(out) if !out.contains("OS=") && out.trim().is_empty() => {}
        Err(e) if e.contains("clé SSH refusée") || e.contains("machine injoignable") => {
            return Err(e);
        }
        _ => {}
    }

    // Repli Windows OpenSSH (cmd.exe / PowerShell)
    let ps_script = "Write-Output '__MCC_OK__'; Write-Output 'OS=windows'; \
        Write-Output ('ARCH=' + $env:PROCESSOR_ARCHITECTURE); \
        $cands = @((Get-Command mcp-control -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1), (Join-Path $env:LOCALAPPDATA 'mcp-control\\mcp-control.exe')); \
        $cli = ($cands | Where-Object { $_ -and (Test-Path $_ -PathType Leaf) } | Select-Object -First 1); \
        Write-Output ('CLI=' + ($cli -as [string])); \
        $cfg = if ($cli) { Split-Path -Parent $cli } else { Join-Path $env:LOCALAPPDATA 'mcp-control' }; \
        Write-Output ('CFGDIR=' + $cfg); \
        $rport = ''; $hello = ''; \
        foreach ($p in 5090, 5091) { \
          try { $r = Invoke-RestMethod -TimeoutSec 1 -Uri ('http://127.0.0.1:' + $p + '/api/hello'); if ($r.app -eq 'mcp-control') { $rport = [string]$p; $hello = ($r | ConvertTo-Json -Compress); break } } catch {} \
        }; \
        Write-Output ('PORT=' + $rport); Write-Output ('HELLO=' + $hello); \
        $mc = @(Get-Process -Name 'mcp-control' -ErrorAction SilentlyContinue).Count; \
        $sc = @(Get-Process -Name 'swarm-control' -ErrorAction SilentlyContinue).Count; \
        Write-Output ('MCP_PROCS=' + $mc); Write-Output ('SWARM_PROCS=' + $sc); Write-Output 'SYSTEMD='";
    let win_cmd = format!(
        "powershell -NoProfile -NonInteractive -Command {}",
        ps_quote(ps_script)?
    );
    let out = ssh_exec_target(target, &win_cmd, connect_timeout)?;
    parse_remote_env_output(&out)
}

pub(crate) fn validate_cli_install_params(url: &str, expected_sha256: &str) -> Result<(), String> {
    const PREFIX: &str = "https://github.com/DeamonDev888/mcp-control/releases/download/";
    if !url.starts_with(PREFIX)
        || url.len() > 512
        || !url
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | ':' | '.' | '-' | '_'))
    {
        return Err("URL de binaire CLI hors périmètre autorisé".to_string());
    }
    if expected_sha256.len() != 64
        || !expected_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("empreinte SHA-256 attendue invalide".to_string());
    }
    Ok(())
}

/// Installe le binaire CLI `mcp-control` sur la machine distante en vérifiant
/// strictement son empreinte SHA-256 avant de le placer en destination finale.
pub fn ssh_install_cli(
    target: &SshTarget<'_>,
    os: &str,
    url: &str,
    expected_sha256: &str,
) -> Result<String, String> {
    validate_cli_install_params(url, expected_sha256)?;
    let os_norm = normalize_remote_os(os);
    if os_norm == "windows" {
        let ps_script = format!(
            "$ErrorActionPreference = 'Stop'; \
            $dir = Join-Path $env:LOCALAPPDATA 'mcp-control'; \
            New-Item -ItemType Directory -Force -Path $dir | Out-Null; \
            $tmp = Join-Path $dir ('.mcp-control.tmp.' + $PID + '.exe'); \
            $bin = Join-Path $dir 'mcp-control.exe'; \
            Invoke-WebRequest -UseBasicParsing -TimeoutSec 60 -Uri {url_q} -OutFile $tmp; \
            $got = (Get-FileHash $tmp -Algorithm SHA256).Hash.ToLowerInvariant(); \
            if ($got -ne {sha_q}) {{ Remove-Item -Force $tmp -ErrorAction SilentlyContinue; throw ('SHA-256 invalide : ' + $got) }}; \
            if (Test-Path $bin) {{ $old = $bin + '.old'; Remove-Item -Force $old -ErrorAction SilentlyContinue; Move-Item -Force $bin $old -ErrorAction SilentlyContinue }}; \
            Move-Item -Force $tmp $bin; \
            Write-Output ('__MCC_INSTALLED__' + $bin)",
            url_q = ps_quote(url)?,
            sha_q = ps_quote(expected_sha256)?,
        );
        let cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps_script)?
        );
        let out = ssh_exec_target(target, &cmd, 15)?;
        return out
            .lines()
            .find_map(|l| l.trim().strip_prefix("__MCC_INSTALLED__").map(String::from))
            .ok_or_else(|| "installation CLI Windows distante incomplète".to_string());
    }
    if os_norm != "linux" && os_norm != "macos" {
        return Err(format!("OS distant non pris en charge pour CLI : {os}"));
    }
    let url_q = posix_shell_quote(url)?;
    let sha_q = posix_shell_quote(expected_sha256)?;
    let cmd = format!(
        "set -e; \
        DIR=\"$HOME/.local/share/mcp-control\"; \
        BIN=\"$DIR/mcp-control\"; \
        TMP=\"$DIR/.mcp-control.tmp.$$\"; \
        mkdir -p \"$DIR\" \"$HOME/.local/bin\"; \
        rm -f \"$TMP\"; \
        if command -v curl >/dev/null 2>&1; then curl -fsSL -m 60 -o \"$TMP\" {url_q}; \
        elif command -v wget >/dev/null 2>&1; then wget -q -T 60 -O \"$TMP\" {url_q}; \
        else echo 'curl ou wget requis' >&2; exit 1; fi; \
        if command -v sha256sum >/dev/null 2>&1; then GOT=$(sha256sum \"$TMP\" | awk '{{print $1}}'); \
        elif command -v shasum >/dev/null 2>&1; then GOT=$(shasum -a 256 \"$TMP\" | awk '{{print $1}}'); \
        elif command -v openssl >/dev/null 2>&1; then GOT=$(openssl dgst -sha256 \"$TMP\" | awk '{{print $NF}}'); \
        else rm -f \"$TMP\"; echo 'sha256sum/shasum introuvable' >&2; exit 1; fi; \
        GOT=$(printf '%s' \"$GOT\" | tr 'A-F' 'a-f'); \
        if [ \"$GOT\" != {sha_q} ]; then rm -f \"$TMP\"; echo \"SHA-256 invalide : $GOT\" >&2; exit 1; fi; \
        chmod 700 \"$TMP\"; \
        mv -f \"$TMP\" \"$BIN\"; \
        ln -sf \"$BIN\" \"$HOME/.local/bin/mcp-control\"; \
        echo \"__MCC_INSTALLED__$BIN\""
    );
    let out = ssh_exec_target(target, &cmd, 15)?;
    out.lines()
        .find_map(|l| l.trim().strip_prefix("__MCC_INSTALLED__").map(String::from))
        .ok_or_else(|| "installation CLI distante incomplète".to_string())
}

/// Démarre `mcp-control` en mode détaché sur la machine distante s'il ne répond pas déjà,
/// puis attend qu'il écoute sur `127.0.0.1:5090` ou `5091`.
pub fn ssh_ensure_cli_running(
    target: &SshTarget<'_>,
    os: &str,
    cli_path: &str,
) -> Result<u16, String> {
    let os_norm = normalize_remote_os(os);
    if os_norm == "windows" {
        let cli_q = ps_quote(cli_path)?;
        let ps_script = format!(
            "$p = $null; \
            foreach ($cand in 5090, 5091) {{ try {{ $r = Invoke-RestMethod -TimeoutSec 1 -Uri ('http://127.0.0.1:' + $cand + '/api/hello'); if ($r.app -eq 'mcp-control') {{ $p = $cand; break }} }} catch {{}} }}; \
            if (-not $p) {{ \
              Start-Process -WindowStyle Hidden -FilePath {cli_q} -ArgumentList '--hidden'; \
              for ($i = 0; $i -lt 8; $i++) {{ \
                Start-Sleep -Milliseconds 500; \
                foreach ($cand in 5090, 5091) {{ try {{ $r = Invoke-RestMethod -TimeoutSec 1 -Uri ('http://127.0.0.1:' + $cand + '/api/hello'); if ($r.app -eq 'mcp-control') {{ $p = $cand; break }} }} catch {{}} }}; \
                if ($p) {{ break }} \
              }} \
            }}; \
            if ($p) {{ Write-Output ('__MCC_RUNNING_PORT__' + $p) }} else {{ throw 'mcp-control distant non joignable après lancement' }}"
        );
        let cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps_script)?
        );
        let out = ssh_exec_target(target, &cmd, 12)?;
        return out
            .lines()
            .find_map(|l| l.trim().strip_prefix("__MCC_RUNNING_PORT__"))
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p > 0)
            .ok_or_else(|| "mcp-control Windows distant non démarré".to_string());
    }

    let cli_q = posix_shell_quote(cli_path)?;
    let cmd = format!(
        "CFGDIR=$(dirname {cli_q}); \
        CAND_PORTS=''; \
        for cf in \"$HOME/.config/mcp-control/config.json\" \"$CFGDIR/config.json\"; do \
          if [ -f \"$cf\" ]; then \
            UP=$(grep -oE '\"ui_port\"[[:space:]]*:[[:space:]]*[0-9]+' \"$cf\" 2>/dev/null | head -n 1 | grep -oE '[0-9]+' || true); \
            if [ -n \"$UP\" ]; then CAND_PORTS=\"$CAND_PORTS $UP\"; fi; \
          fi; \
        done; \
        CAND_PORTS=\"$CAND_PORTS 5090 5091 5092 5093 5094 5095 5096 5097 5098 5099\"; \
        probe_hello() {{ \
          SEEN=' '; \
          for port in $CAND_PORTS; do \
            case \"$SEEN\" in *\" $port \"*) continue;; esac; SEEN=\"$SEEN$port \"; \
            H=''; \
            if command -v curl >/dev/null 2>&1; then H=$(curl -fsS -m 2 \"http://127.0.0.1:$port/api/hello\" 2>/dev/null || true); \
            elif command -v wget >/dev/null 2>&1; then H=$(wget -qO- -T 2 \"http://127.0.0.1:$port/api/hello\" 2>/dev/null || true); fi; \
            if [ -n \"$H\" ] && printf '%s' \"$H\" | grep -q '\"mcp-control\"'; then echo \"$port\"; return 0; fi; \
          done; \
          return 1; \
        }}; \
        P=$(probe_hello || true); \
        if [ -z \"$P\" ] && command -v pgrep >/dev/null 2>&1 && pgrep -x mcp-control >/dev/null 2>&1; then \
          j=0; \
          while [ $j -lt 6 ]; do \
            sleep 0.5; \
            P=$(probe_hello || true); \
            if [ -n \"$P\" ]; then break; fi; \
            j=$((j + 1)); \
          done; \
        fi; \
        if [ -z \"$P\" ]; then \
          nohup {cli_q} </dev/null >/dev/null 2>&1 & \
          i=0; \
          while [ $i -lt 8 ]; do \
            sleep 0.5; \
            P=$(probe_hello || true); \
            if [ -n \"$P\" ]; then break; fi; \
            i=$((i + 1)); \
          done; \
        fi; \
        if [ -n \"$P\" ]; then echo \"__MCC_RUNNING_PORT__$P\"; else echo 'non démarré' >&2; exit 1; fi"
    );
    let out = ssh_exec_target(target, &cmd, 15)?;
    out.lines()
        .find_map(|l| l.trim().strip_prefix("__MCC_RUNNING_PORT__"))
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&p| p > 0)
        .ok_or_else(|| "mcp-control distant non démarré".to_string())
}

/// Arrête l'instance `mcp-control` distante (et le service systemd utilisateur éventuel)
/// sans la relancer.
pub fn ssh_stop_cli(
    target: &SshTarget<'_>,
    os: &str,
    current_port: Option<u16>,
    stop_systemd: bool,
) -> Result<(), String> {
    let os_norm = normalize_remote_os(os);
    if os_norm != "windows" && stop_systemd {
        let _ = ssh_exec_target(
            target,
            "if command -v systemctl >/dev/null 2>&1; then \
               systemctl --user stop mcp-control 2>/dev/null || true; \
             fi",
            8,
        );
    }
    if let Some(port) = current_port {
        let listeners = ssh_port_listeners(target, Some(os_norm.as_str()), port);
        let pids: Vec<u32> = listeners.into_iter().map(|(p, _)| p).collect();
        if !pids.is_empty() {
            let _ = ssh_kill_pids(target, Some(os_norm.as_str()), &pids, false);
            if os_norm != "windows" {
                let wait_cmd = format!(
                    "i=0; while [ $i -lt 12 ]; do kill -0 {} 2>/dev/null || break; sleep 0.25; i=$((i+1)); done; sleep 0.5",
                    pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" ")
                );
                let _ = ssh_exec_target(target, &wait_cmd, 8);
            } else {
                std::thread::sleep(std::time::Duration::from_millis(800));
            }
            return Ok(());
        }
    }
    if os_norm == "windows" {
        let ps = "Get-Process -Name 'mcp-control' -ErrorAction SilentlyContinue | Stop-Process -ErrorAction SilentlyContinue";
        let q = ps_quote(ps)?;
        ssh_exec_target(
            target,
            &format!("powershell -NoProfile -NonInteractive -Command {q}"),
            8,
        )?;
        std::thread::sleep(std::time::Duration::from_millis(800));
    } else {
        ssh_exec_target(
            target,
            "pkill -TERM -x mcp-control 2>/dev/null || true; \
             i=0; while [ $i -lt 12 ]; do pgrep -x mcp-control >/dev/null 2>&1 || break; sleep 0.25; i=$((i+1)); done; \
             sleep 0.5",
            8,
        )?;
    }
    Ok(())
}

/// Arrête l'instance `mcp-control` distante (si active sur le port connu ou 5090/5091)
/// puis relance le nouveau binaire via `ssh_ensure_cli_running`.
pub fn ssh_restart_cli(
    target: &SshTarget<'_>,
    os: &str,
    cli_path: &str,
    current_port: Option<u16>,
) -> Result<u16, String> {
    let _ = ssh_stop_cli(target, os, current_port, false);
    ssh_ensure_cli_running(target, os, cli_path)
}

/// Déduplique les processus `mcp-control` en double sur la machine distante en
/// conservant en priorité celui qui écoute sur `active_port` (ou le plus ancien).
/// Retourne le nombre de processus supplémentaires arrêtés.
pub fn ssh_dedup_cli(
    target: &SshTarget<'_>,
    os: &str,
    active_port: Option<u16>,
) -> Result<u32, String> {
    let os_norm = normalize_remote_os(os);
    let keep_pid = active_port
        .and_then(|p| {
            ssh_port_listeners(target, Some(os_norm.as_str()), p)
                .into_iter()
                .next()
        })
        .map(|(pid, _)| pid);

    let pids: Vec<u32> = if os_norm == "windows" {
        let ps = "Get-Process -Name 'mcp-control' -ErrorAction SilentlyContinue | Sort-Object StartTime | ForEach-Object { $_.Id }";
        let cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(ps)?
        );
        ssh_exec_target(target, &cmd, 8)?
            .lines()
            .filter_map(|l| l.trim().parse::<u32>().ok())
            .collect()
    } else {
        ssh_exec_target(
            target,
            "pgrep -x mcp-control 2>/dev/null | sort -n || true",
            8,
        )?
        .lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .collect()
    };

    if pids.len() <= 1 {
        return Ok(0);
    }
    let keep = keep_pid.filter(|kp| pids.contains(kp)).unwrap_or(pids[0]);
    let extras: Vec<u32> = pids.into_iter().filter(|&p| p != keep).collect();
    if extras.is_empty() {
        return Ok(0);
    }
    ssh_kill_pids(target, Some(os_norm.as_str()), &extras, false)?;
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(extras.len() as u32)
}
