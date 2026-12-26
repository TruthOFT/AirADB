use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Windows 本地目录中的单条文件/文件夹记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub size_label: String,
}

/// 常用 Windows 快捷目录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalRoot {
    pub label: String,
    pub path: String,
}

/// 本地浏览初始化/刷新响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDirResponse {
    pub current_path: String,
    pub parent_path: Option<String>,
    pub entries: Vec<LocalEntry>,
    pub roots: Vec<LocalRoot>,
}

/// 获取默认打开的 Windows 本地目录（优先桌面，其次用户目录，最后当前目录）。
pub fn default_local_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        let desktop = home.join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\"))
}

/// 返回常用的 Windows 快捷位置（桌面、下载、文档以及当前存在的盘符）。
pub fn quick_local_roots() -> Vec<LocalRoot> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        for (label, sub) in [("桌面", "Desktop"), ("下载", "Downloads"), ("文档", "Documents")] {
            let p = home.join(sub);
            if p.is_dir() {
                roots.push(LocalRoot {
                    label: label.to_string(),
                    path: p.to_string_lossy().to_string(),
                });
            }
        }
    }

    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let drive = format!("{}:\\", letter as char);
            let path = PathBuf::from(&drive);
            if path.exists() {
                roots.push(LocalRoot {
                    label: format!("{}:", letter as char),
                    path: drive,
                });
            }
        }
    }

    roots
}

/// 读取指定 Windows 本地目录下的文件夹和文件（文件夹排前，按名称排序）。
pub fn list_local_dir(dir: &Path) -> Result<LocalDirResponse, String> {
    let read_dir = std::fs::read_dir(dir)
        .map_err(|e| format!("无法读取本地目录 {}: {e}", dir.display()))?;

    let mut entries = Vec::new();
    for item in read_dir {
        let Ok(entry) = item else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        entries.push(LocalEntry {
            name,
            path: path.to_string_lossy().to_string(),
            is_dir,
            size,
            size_label: if is_dir {
                "文件夹".to_string()
            } else {
                format_size(size)
            },
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(LocalDirResponse {
        current_path: dir.to_string_lossy().to_string(),
        parent_path: dir.parent().map(|p| p.to_string_lossy().to_string()),
        entries,
        roots: quick_local_roots(),
    })
}

/// 在 Windows 本地指定目录下创建新文件夹。
pub fn create_local_dir(parent_dir: &Path, name: &str) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('\\')
        || clean == "."
        || clean == ".."
    {
        return Err("请输入合法的文件夹名称".to_string());
    }
    let target = parent_dir.join(clean);
    if target.exists() {
        return Err(format!("已存在同名文件或文件夹: {clean}"));
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("创建文件夹失败: {e}"))?;
    Ok(format!("已创建文件夹 {clean}"))
}

/// 重命名 Windows 本地文件或文件夹。
pub fn rename_local_item(old_path: &Path, new_name: &str) -> Result<String, String> {
    let clean = new_name.trim();
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('\\')
        || clean == "."
        || clean == ".."
    {
        return Err("请输入合法的新名称".to_string());
    }
    let parent = old_path
        .parent()
        .ok_or_else(|| "无法确定所在上级目录".to_string())?;
    let dest = parent.join(clean);
    if dest.exists() {
        return Err(format!("目标名称已存在: {clean}"));
    }
    std::fs::rename(old_path, &dest).map_err(|e| format!("重命名失败: {e}"))?;
    Ok(format!("已重命名为 {clean}"))
}

/// 读取当前 Windows 桌面壁纸缓存图片字节（用于 Material You 动态取色）。
pub fn read_windows_wallpaper_bytes() -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        if let Some(app_data) = std::env::var_os("APPDATA") {
            let transcoded = PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Themes")
                .join("TranscodedWallpaper");
            if transcoded.is_file() {
                return std::fs::read(&transcoded)
                    .map_err(|e| format!("读取桌面壁纸失败: {e}"));
            }
        }
        Err("未找到 Windows 当前桌面壁纸缓存（TranscodedWallpaper）".to_string())
    }
    #[cfg(not(windows))]
    {
        Err("当前仅支持读取 Windows 桌面壁纸".to_string())
    }
}

/// 把字节数格式化为易读的大小字符串。
pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2.0 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn test_list_local_dir_current() {
        let cwd = std::env::current_dir().unwrap();
        let res = list_local_dir(&cwd).unwrap();
        assert!(res.entries.iter().any(|e| e.name == "Cargo.toml" && !e.is_dir));
    }
}
