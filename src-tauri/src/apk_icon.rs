use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

use crate::adb::exec_adb;

fn icon_cache_dir() -> PathBuf {
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local_app_data).join("AirADB").join("icon_cache");
    }
    PathBuf::from("icon_cache")
}

fn cache_file_path(package_name: &str) -> PathBuf {
    let safe: String = package_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    icon_cache_dir().join(format!("{safe}.txt"))
}

fn exec_adb_raw(serial: &str, remote_cmd: &str) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("adb");
    cmd.args(["-s", serial, "exec-out", remote_cmd]);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("exec-out 失败: {e}"))?;
    if !out.status.success() {
        return Err("adb exec-out 返回失败".to_string());
    }
    Ok(out.stdout)
}

fn shell_quote(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

/// 获取应用图标的 Data URL (`data:image/png;base64,...` 或 `data:image/webp;base64,...`)，带本地缓存。
pub fn get_app_icon_data_url(
    serial: &str,
    package_name: &str,
    apk_path_hint: Option<&str>,
) -> Result<Option<String>, String> {
    let cache_path = cache_file_path(package_name);
    if let Ok(cached) = std::fs::read_to_string(&cache_path) {
        let trimmed = cached.trim();
        if trimmed.starts_with("data:image/") {
            return Ok(Some(trimmed.to_string()));
        }
    }

    let apk_path = match apk_path_hint.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => p.to_string(),
        None => {
            let out = exec_adb(&["-s", serial, "shell", "pm", "path", package_name])?;
            match out
                .lines()
                .find_map(|l| l.trim().strip_prefix("package:").map(|s| s.trim().to_string()))
            {
                Some(p) => p,
                None => return Ok(None),
            }
        }
    };

    let q_apk = shell_quote(&apk_path);

    // 1. 优先用手机端 zipinfo -1 快速匹配标准图标名（耗时最短，不拉取 arsc）
    let mut chosen_entry: Option<String> = None;
    if let Ok(zip_list) = exec_adb(&["-s", serial, "shell", &format!("zipinfo -1 {q_apk}")]) {
        chosen_entry = pick_best_heuristic_icon(&zip_list);
    }

    // 2. 若资源名被混淆（如微信/支付宝/Authenticator）或纯 adaptive XML，则拉取 Manifest + resources.arsc 精确解析
    if chosen_entry.is_none() {
        chosen_entry = resolve_icon_via_manifest_arsc(serial, &q_apk);
    }

    let Some(entry) = chosen_entry else {
        return Ok(None);
    };

    let q_entry = shell_quote(&entry);
    let bytes = exec_adb_raw(serial, &format!("unzip -p {q_apk} {q_entry}"))?;
    let Some(mime) = detect_image_mime(&bytes) else {
        return Ok(None);
    };

    let data_url = format!("data:{mime};base64,{}", encode_base64(&bytes));
    let _ = std::fs::create_dir_all(icon_cache_dir());
    let _ = std::fs::write(&cache_path, &data_url);

    Ok(Some(data_url))
}

fn resolve_icon_via_manifest_arsc(serial: &str, q_apk: &str) -> Option<String> {
    let manifest = exec_adb_raw(serial, &format!("unzip -p {q_apk} AndroidManifest.xml")).ok()?;
    let icon_res_id = parse_manifest_icon_res_id(&manifest)?;
    let arsc = exec_adb_raw(serial, &format!("unzip -p {q_apk} resources.arsc")).ok()?;

    let candidates = lookup_arsc_resource_paths(&arsc, icon_res_id);
    if let Some(raster) = pick_highest_density_raster(&candidates) {
        return Some(raster);
    }

    // 如果指向 adaptive-icon XML，则解析 <foreground android:drawable="@0x7f...">
    if let Some((_density, xml_path)) = candidates.iter().find(|(_, p)| p.ends_with(".xml")) {
        let q_xml = shell_quote(xml_path);
        if let Ok(xml_bytes) = exec_adb_raw(serial, &format!("unzip -p {q_apk} {q_xml}")) {
            if let Some(fg_res_id) = parse_adaptive_foreground_res_id(&xml_bytes) {
                let fg_candidates = lookup_arsc_resource_paths(&arsc, fg_res_id);
                if let Some(fg_raster) = pick_highest_density_raster(&fg_candidates) {
                    return Some(fg_raster);
                }
            }
        }
    }

    None
}

fn pick_highest_density_raster(candidates: &[(u16, String)]) -> Option<String> {
    let mut best: Option<(i32, &str)> = None;
    for (density, path) in candidates {
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".png") && !lower.ends_with(".webp") && !lower.ends_with(".jpg") {
            continue;
        }
        let d_score = match *density {
            640 => 50,
            480 => 60,
            320 => 55,
            240 => 40,
            160 => 30,
            120 => 20,
            0 => 35,
            _ => 25,
        };
        if best.is_none_or(|(b, _)| d_score > b) {
            best = Some((d_score, path.as_str()));
        }
    }
    best.map(|(_, p)| p.to_string())
}

pub(crate) fn pick_best_heuristic_icon(zip_list: &str) -> Option<String> {
    let mut best: Option<(i32, &str)> = None;
    for raw in zip_list.lines() {
        let path = raw.trim();
        let lower = path.to_ascii_lowercase();
        if !lower.starts_with("res/") {
            continue;
        }
        if !lower.ends_with(".png") && !lower.ends_with(".webp") {
            continue;
        }
        if lower.ends_with(".9.png") {
            continue;
        }
        let fname = lower.rsplit('/').next().unwrap_or("");
        let stem = fname.split('.').next().unwrap_or("");

        let name_score = match stem {
            "ic_launcher_round" => 120,
            "ic_launcher" => 115,
            "app_icon" | "ic_app_launcher" => 100,
            "ic_launcher_foreground" => 70,
            "icon" => 80,
            _ if stem.starts_with("ic_launcher") && !stem.contains("background") => 90,
            _ => continue,
        };

        let dir_score = if lower.contains("mipmap") { 20 } else { 0 };
        let density_score = if lower.contains("xxhdpi") {
            30
        } else if lower.contains("xhdpi") {
            28
        } else if lower.contains("xxxhdpi") {
            26
        } else if lower.contains("hdpi") {
            20
        } else if lower.contains("mdpi") {
            12
        } else {
            10
        };

        let total = name_score + dir_score + density_score;
        if best.is_none_or(|(b, _)| total > b) {
            best = Some((total, path));
        }
    }
    best.map(|(_, p)| p.to_string())
}

fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(triple >> 18) & 0x3F] as char);
        out.push(TABLE[(triple >> 12) & 0x3F] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(triple >> 6) & 0x3F] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[triple & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

// === 二进制整数读取辅助 ===

fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    let slice: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

fn read_i32(b: &[u8], off: usize) -> Option<i32> {
    let slice: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(slice))
}

/// 解析 Android ResStringPool (`type = 0x0001`)
fn parse_string_pool(chunk: &[u8]) -> Vec<String> {
    let Some(str_count) = read_u32(chunk, 8).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(flags) = read_u32(chunk, 16) else {
        return Vec::new();
    };
    let Some(strings_start) = read_u32(chunk, 20).map(|v| v as usize) else {
        return Vec::new();
    };
    let is_utf8 = (flags & (1 << 8)) != 0;
    let offsets_base = 28usize;

    let mut out = Vec::with_capacity(str_count.min(65536));
    for i in 0..str_count {
        let Some(rel_off) = read_u32(chunk, offsets_base + i * 4).map(|v| v as usize) else {
            out.push(String::new());
            continue;
        };
        let mut pos = strings_start + rel_off;
        if pos >= chunk.len() {
            out.push(String::new());
            continue;
        }
        if is_utf8 {
            // utf16 len + utf8 len
            let (_, adv1) = read_len8(chunk, pos);
            pos += adv1;
            let (byte_len, adv2) = read_len8(chunk, pos);
            pos += adv2;
            let end = (pos + byte_len).min(chunk.len());
            out.push(String::from_utf8_lossy(&chunk[pos..end]).to_string());
        } else {
            let (u16_len, adv) = read_len16(chunk, pos);
            pos += adv;
            let end = (pos + u16_len * 2).min(chunk.len());
            let mut units = Vec::with_capacity(u16_len);
            let mut p = pos;
            while p + 1 < end {
                units.push(u16::from_le_bytes([chunk[p], chunk[p + 1]]));
                p += 2;
            }
            out.push(String::from_utf16_lossy(&units));
        }
    }
    out
}

fn read_len8(b: &[u8], pos: usize) -> (usize, usize) {
    let Some(&first) = b.get(pos) else {
        return (0, 0);
    };
    if (first & 0x80) != 0 {
        let second = b.get(pos + 1).copied().unwrap_or(0);
        ((((first & 0x7F) as usize) << 8) | (second as usize), 2)
    } else {
        (first as usize, 1)
    }
}

fn read_len16(b: &[u8], pos: usize) -> (usize, usize) {
    let Some(first) = read_u16(b, pos) else {
        return (0, 0);
    };
    if (first & 0x8000) != 0 {
        let second = read_u16(b, pos + 2).unwrap_or(0);
        ((((first & 0x7FFF) as usize) << 16) | (second as usize), 4)
    } else {
        (first as usize, 2)
    }
}

/// 从二进制 `AndroidManifest.xml` 提取 `<application android:roundIcon / android:icon>` 的资源 ID。
pub(crate) fn parse_manifest_icon_res_id(data: &[u8]) -> Option<u32> {
    parse_axml_attr_ref(data, "application", &["roundIcon", "icon"])
}

/// 从二进制 `adaptive-icon` XML 提取 `<foreground android:drawable>` 的资源 ID。
pub(crate) fn parse_adaptive_foreground_res_id(data: &[u8]) -> Option<u32> {
    parse_axml_attr_ref(data, "foreground", &["drawable"])
}

fn parse_axml_attr_ref(data: &[u8], target_tag: &str, attr_names: &[&str]) -> Option<u32> {
    if read_u16(data, 0) != Some(0x0003) {
        return None;
    }
    let mut pos = read_u16(data, 2)? as usize;
    let mut strings: Vec<String> = Vec::new();

    while pos + 8 <= data.len() {
        let chunk_type = read_u16(data, pos)?;
        let header_size = read_u16(data, pos + 2)? as usize;
        let chunk_size = read_u32(data, pos + 4)? as usize;
        if chunk_size < 8 || pos + chunk_size > data.len() {
            break;
        }
        let chunk = &data[pos..pos + chunk_size];

        if chunk_type == 0x0001 {
            strings = parse_string_pool(chunk);
        } else if chunk_type == 0x0102 && chunk.len() >= header_size + 20 {
            // RES_XML_START_ELEMENT_TYPE
            let ext = header_size;
            let name_idx = read_i32(chunk, ext + 4).unwrap_or(-1);
            let tag_name = usize::try_from(name_idx)
                .ok()
                .and_then(|idx| strings.get(idx))
                .map(String::as_str)
                .unwrap_or("");

            if tag_name == target_tag {
                let attr_start = read_u16(chunk, ext + 8).unwrap_or(20) as usize;
                let attr_size = read_u16(chunk, ext + 10).unwrap_or(20) as usize;
                let attr_count = read_u16(chunk, ext + 12).unwrap_or(0) as usize;

                let mut best: Option<(usize, u32)> = None;
                for i in 0..attr_count {
                    let aoff = ext + attr_start + i * attr_size;
                    if aoff + 20 > chunk.len() {
                        break;
                    }
                    let aname_idx = read_i32(chunk, aoff + 4).unwrap_or(-1);
                    let aname = usize::try_from(aname_idx)
                        .ok()
                        .and_then(|idx| strings.get(idx))
                        .map(String::as_str)
                        .unwrap_or("");

                    if let Some(priority) = attr_names.iter().position(|&cand| cand == aname) {
                        let data_type = chunk[aoff + 15];
                        let val_data = read_u32(chunk, aoff + 16).unwrap_or(0);
                        // TYPE_REFERENCE = 0x01
                        if data_type == 0x01 && val_data != 0 {
                            if best.is_none_or(|(bp, _)| priority < bp) {
                                best = Some((priority, val_data));
                            }
                        }
                    }
                }
                if let Some((_, res_id)) = best {
                    return Some(res_id);
                }
            }
        }

        pos += chunk_size;
    }

    None
}

/// 在 `resources.arsc` 中查找指定 `res_id`（如 `0x7F0D0001`）映射到的所有文件路径及屏幕密度。
pub(crate) fn lookup_arsc_resource_paths(arsc: &[u8], res_id: u32) -> Vec<(u16, String)> {
    let mut results = Vec::new();
    if read_u16(arsc, 0) != Some(0x0002) {
        return results;
    }
    let target_pkg = (res_id >> 24) & 0xFF;
    let target_type = ((res_id >> 16) & 0xFF) as u8;
    let target_entry = (res_id & 0xFFFF) as usize;

    let mut pos = read_u16(arsc, 2).unwrap_or(12) as usize;
    let mut global_strings: Vec<String> = Vec::new();

    while pos + 8 <= arsc.len() {
        let Some(chunk_type) = read_u16(arsc, pos) else {
            break;
        };
        let Some(header_size) = read_u16(arsc, pos + 2).map(|v| v as usize) else {
            break;
        };
        let Some(chunk_size) = read_u32(arsc, pos + 4).map(|v| v as usize) else {
            break;
        };
        if chunk_size < 8 || pos + chunk_size > arsc.len() {
            break;
        }
        let chunk = &arsc[pos..pos + chunk_size];

        if chunk_type == 0x0001 && global_strings.is_empty() {
            global_strings = parse_string_pool(chunk);
        } else if chunk_type == 0x0200 {
            let pkg_id = read_u32(chunk, 8).unwrap_or(0);
            if pkg_id == target_pkg {
                let mut sub_pos = header_size;
                while sub_pos + 8 <= chunk.len() {
                    let Some(st) = read_u16(chunk, sub_pos) else {
                        break;
                    };
                    let Some(sh) = read_u16(chunk, sub_pos + 2).map(|v| v as usize) else {
                        break;
                    };
                    let Some(ss) = read_u32(chunk, sub_pos + 4).map(|v| v as usize) else {
                        break;
                    };
                    if ss < 8 || sub_pos + ss > chunk.len() {
                        break;
                    }
                    let sub = &chunk[sub_pos..sub_pos + ss];

                    // RES_TABLE_TYPE_TYPE = 0x0201
                    if st == 0x0201 && sub.len() >= sh {
                        let type_id = sub[8];
                        if type_id == target_type {
                            let entry_count = read_u32(sub, 12).unwrap_or(0) as usize;
                            let entries_start = read_u32(sub, 16).unwrap_or(0) as usize;
                            let cfg_size = read_u32(sub, 20).unwrap_or(0);
                            let density = if cfg_size >= 16 {
                                read_u16(sub, 32).unwrap_or(0)
                            } else {
                                0
                            };

                            if target_entry < entry_count {
                                if let Some(rel_off) = read_u32(sub, sh + target_entry * 4) {
                                    if rel_off != 0xFFFF_FFFF {
                                        let e_off = entries_start + rel_off as usize;
                                        if e_off + 16 <= sub.len() {
                                            let flags = read_u16(sub, e_off + 2).unwrap_or(0);
                                            if (flags & 0x0001) == 0 {
                                                // Simple ResTable_entry (8 bytes) + Res_value (8 bytes)
                                                let val_type = sub[e_off + 11];
                                                let str_idx =
                                                    read_u32(sub, e_off + 12).unwrap_or(u32::MAX)
                                                        as usize;
                                                if val_type == 0x03 {
                                                    if let Some(p) = global_strings.get(str_idx) {
                                                        results.push((density, p.clone()));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    sub_pos += ss;
                }
            }
        }
        pos += chunk_size;
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pick_best_heuristic_icon() {
        let list = "\
res/drawable/bg.png
res/mipmap-mdpi-v4/ic_launcher.webp
res/mipmap-xxhdpi-v4/ic_launcher_round.webp
res/mipmap-xhdpi-v4/ic_launcher.webp
res/drawable-hdpi-v4/notification_icon.9.png
";
        assert_eq!(
            pick_best_heuristic_icon(list),
            Some("res/mipmap-xxhdpi-v4/ic_launcher_round.webp".to_string())
        );
    }

    #[test]
    fn test_encode_base64() {
        assert_eq!(encode_base64(b"AirADB"), "QWlyQURC");
    }
}
