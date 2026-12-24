use crate::state::{hidden_command, AppError, AppResult, GpuInfo, GpuVendor};
use serde_json::Value;
use std::process::Command;

pub fn detect_gpu() -> AppResult<GpuInfo> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$items = Get-CimInstance -ClassName Win32_VideoController |
  Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic|Remote Display|Virtual' } |
  Select-Object -First 4 Name, DriverVersion, AdapterRAM, PNPDeviceID
$items | ConvertTo-Json -Compress
"#;
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    hidden_command(&mut cmd);
    let output = cmd.output()?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(AppError(format!(
            "Détection GPU impossible : {}",
            err.trim()
        )));
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(unknown_gpu("Aucun GPU physique détecté par WMI"));
    }
    let json: Value = serde_json::from_str(trimmed).unwrap_or(Value::Null);
    let entries: Vec<&Value> = match &json {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![&json],
        _ => Vec::new(),
    };

    // Prefer discrete GPU over integrated when both are reported.
    let mut best: Option<GpuInfo> = None;
    for entry in entries {
        let name = entry.get("Name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let driver_version = entry
            .get("DriverVersion")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let vram_mb = entry
            .get("AdapterRAM")
            .and_then(|v| v.as_u64())
            .map(|bytes| (bytes / (1024 * 1024)).max(1));
        let vendor = detect_vendor(name);
        let candidate = GpuInfo {
            is_rtx: vendor == GpuVendor::Nvidia && name.to_uppercase().contains("RTX"),
            is_rdna3_or_4: vendor == GpuVendor::Amd
                && (regex::Regex::new(r"(?i)\bRX\s*[789]\d{3}\b")
                    .map(|r| r.is_match(name))
                    .unwrap_or(false)),
            is_arc: vendor == GpuVendor::Intel && name.to_uppercase().contains("ARC"),
            name: name.to_string(),
            vendor,
            driver_version,
            vram_mb,
            note: None,
        };
        let discrete_score = match (&candidate.vendor, candidate.is_rtx, candidate.is_rdna3_or_4, candidate.is_arc) {
            (GpuVendor::Nvidia, true, _, _) => 4,
            (GpuVendor::Amd, _, true, _) => 4,
            (GpuVendor::Intel, _, _, true) => 4,
            (GpuVendor::Nvidia, _, _, _) => 3,
            (GpuVendor::Amd, _, _, _) => 3,
            (GpuVendor::Intel, _, _, _) => 3,
            _ => 1,
        };
        let best_score = best
            .as_ref()
            .map(|b| match (&b.vendor, b.is_rtx, b.is_rdna3_or_4, b.is_arc) {
                (GpuVendor::Nvidia, true, _, _) => 4,
                (GpuVendor::Amd, _, true, _) => 4,
                (GpuVendor::Intel, _, _, true) => 4,
                (GpuVendor::Nvidia, _, _, _) => 3,
                (GpuVendor::Amd, _, _, _) => 3,
                (GpuVendor::Intel, _, _, _) => 3,
                _ => 1,
            })
            .unwrap_or(0);
        if discrete_score >= best_score {
            best = Some(candidate);
        }
    }
    Ok(best.unwrap_or_else(|| unknown_gpu("Aucun GPU exploitable détecté")))
}

fn detect_vendor(name: &str) -> GpuVendor {
    let upper = name.to_uppercase();
    if upper.contains("NVIDIA") || upper.contains("GEFORCE") || upper.contains("QUADRO") {
        GpuVendor::Nvidia
    } else if upper.contains("AMD") || upper.contains("RADEON") || upper.contains("ATI ") {
        GpuVendor::Amd
    } else if upper.contains("INTEL") || upper.contains("ARC") || upper.contains("IRIS") {
        GpuVendor::Intel
    } else {
        GpuVendor::Other
    }
}

fn unknown_gpu(note: &str) -> GpuInfo {
    GpuInfo {
        name: "GPU inconnu".to_string(),
        vendor: GpuVendor::Other,
        driver_version: String::new(),
        vram_mb: None,
        is_rtx: false,
        is_rdna3_or_4: false,
        is_arc: false,
        note: Some(note.to_string()),
    }
}
