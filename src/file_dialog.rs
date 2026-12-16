use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileFilterKind {
    Image,
    Audio,
    Config,
}

/// Кросплатформний діалог відкриття файлу (Linux: zenity/kdialog, Windows: WinForms через PowerShell).
pub fn pick_open_file(title: &str, filter: FileFilterKind, initial_dir: Option<&str>) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return pick_file_windows(title, filter, initial_dir, false);
    }

    #[cfg(not(target_os = "windows"))]
    {
        pick_open_file_linux(title, filter, initial_dir)
    }
}

/// Кросплатформний діалог збереження файлу (для `.cfg`).
pub fn pick_save_file(title: &str, filter: FileFilterKind, default_path: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return pick_file_windows(title, filter, Some(default_path), true);
    }

    #[cfg(not(target_os = "windows"))]
    {
        pick_save_file_linux(title, filter, default_path)
    }
}

#[cfg(not(target_os = "windows"))]
fn pick_open_file_linux(
    title: &str,
    filter: FileFilterKind,
    initial_dir: Option<&str>,
) -> Option<PathBuf> {
    let (zenity_filter, kdialog_filter) = match filter {
        FileFilterKind::Image => (
            "Картинки (PNG, JPG, WEBP) | *.png *.jpg *.jpeg *.webp *.PNG *.JPG *.JPEG *.WEBP",
            "*.png *.jpg *.jpeg *.webp|Images",
        ),
        FileFilterKind::Audio => (
            "Аудіо (MP3, OGG, WAV) | *.mp3 *.ogg *.wav *.MP3 *.OGG *.WAV",
            "*.mp3 *.ogg *.wav|Audio",
        ),
        FileFilterKind::Config => ("Конфіг GS2 (*.cfg) | *.cfg *.CFG", "*.cfg|GS2 Config"),
    };

    let mut args = vec![
        "--file-selection".to_string(),
        format!("--title={}", title),
        format!("--file-filter={}", zenity_filter),
        "--file-filter=Усі файли | *".to_string(),
    ];
    if let Some(dir) = initial_dir {
        args.push(format!("--filename={}/", dir.trim_end_matches('/')));
    }

    if let Ok(output) = Command::new("zenity").args(&args).output() {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        return None;
    }

    let start_dir = initial_dir.unwrap_or(".");
    if let Ok(output) = Command::new("kdialog")
        .args(["--getopenfilename", start_dir, kdialog_filter])
        .output()
    {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }

    None
}

#[cfg(not(target_os = "windows"))]
fn pick_save_file_linux(
    title: &str,
    filter: FileFilterKind,
    default_path: &str,
) -> Option<PathBuf> {
    let (zenity_filter, kdialog_filter) = match filter {
        FileFilterKind::Config => ("Конфіг GS2 (*.cfg) | *.cfg *.CFG", "*.cfg|GS2 Config"),
        FileFilterKind::Image => ("Картинки (*.png) | *.png", "*.png|Images"),
        FileFilterKind::Audio => ("Аудіо (*.wav) | *.wav", "*.wav|Audio"),
    };

    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            "--save",
            "--confirm-overwrite",
            &format!("--title={}", title),
            &format!("--filename={}", default_path),
            &format!("--file-filter={}", zenity_filter),
            "--file-filter=Усі файли | *",
        ])
        .output()
    {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        return None;
    }

    if let Ok(output) = Command::new("kdialog")
        .args(["--getsavefilename", default_path, kdialog_filter])
        .output()
    {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn pick_file_windows(
    title: &str,
    filter: FileFilterKind,
    initial: Option<&str>,
    save_mode: bool,
) -> Option<PathBuf> {
    let win_filter = match filter {
        FileFilterKind::Image => "Images (*.png;*.jpg;*.jpeg;*.webp)|*.png;*.jpg;*.jpeg;*.webp|All files (*.*)|*.*",
        FileFilterKind::Audio => "Audio (*.mp3;*.ogg;*.wav)|*.mp3;*.ogg;*.wav|All files (*.*)|*.*",
        FileFilterKind::Config => "GS2 Config (*.cfg)|*.cfg|All files (*.*)|*.*",
    };

    let safe_title = title.replace('\'', "''");
    let dialog_class = if save_mode {
        "System.Windows.Forms.SaveFileDialog"
    } else {
        "System.Windows.Forms.OpenFileDialog"
    };

    let init_line = match (save_mode, initial) {
        (true, Some(path)) => {
            let p = PathBuf::from(path);
            let dir = p
                .parent()
                .and_then(|d| std::fs::canonicalize(d).ok())
                .map(|d| d.to_string_lossy().replace('\'', "''"));
            let fname = p
                .file_name()
                .map(|n| n.to_string_lossy().replace('\'', "''"))
                .unwrap_or_default();
            let mut s = String::new();
            if let Some(d) = dir {
                s.push_str(&format!("$d.InitialDirectory = '{}'; ", d));
            }
            if !fname.is_empty() {
                s.push_str(&format!("$d.FileName = '{}'; ", fname));
            }
            s
        }
        (false, Some(dir)) => std::fs::canonicalize(dir)
            .ok()
            .map(|d| format!("$d.InitialDirectory = '{}'; ", d.to_string_lossy().replace('\'', "''")))
            .unwrap_or_default(),
        _ => String::new(),
    };

    let script = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object {dialog_class}; \
         $d.Title = '{safe_title}'; \
         $d.Filter = '{win_filter}'; \
         {init_line}\
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ \
             [Console]::Out.Write($d.FileName) \
         }}"
    );

    let output = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .ok()?;

    if output.status.success() {
        let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}
