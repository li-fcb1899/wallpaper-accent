//!壁纸
use std::ffi::c_void;
use std::fs::read_dir;
use std::iter::once;
use std::os::windows::prelude::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};

const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "bmp", "gif", "webp"];

pub(crate) fn collect_images(folder: &Path, recurse: bool) -> Result<Vec<PathBuf>, String> {
    fn walk(dir: &Path, recurse: bool, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                if recurse {
                    walk(&path, recurse, out)?;
                }
            } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                    out.push(path);
                }
            }
        }
        Ok(())
    }

    if !folder.is_dir() {
        return Err(format!("图片文件夹不存在：{}", folder.display()));
    }
    let mut images = Vec::new();
    walk(folder, recurse, &mut images).map_err(|e| format!("扫描目录失败: {e}"))?;
    if images.is_empty() {
        return Err(format!("文件夹中没有找到图片：{}", folder.display()));
    }
    Ok(images)
}

pub(crate) fn set(image: &Path) -> Result<(), String> {
    if !image.is_file() {
        return Err(format!("图片不存在：{}", image.display()));
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let desktop = hkcu
        .open_subkey_with_flags(r"Control Panel\Desktop", KEY_WRITE)
        .map_err(|e| format!("打开 Desktop 键失败: {e}"))?;

    // WallpaperStyle = 10：填充；TileWallpaper = 0：不平铺
    desktop
        .set_value("WallpaperStyle", &"10")
        .map_err(|e| format!("写 WallpaperStyle 失败: {e}"))?;
    desktop
        .set_value("TileWallpaper", &"0")
        .map_err(|e| format!("写 TileWallpaper 失败: {e}"))?;
    desktop
        .set_value("WallPaper", &image.to_string_lossy().into_owned())
        .map_err(|e| format!("写 WallPaper 失败: {e}"))?;

    // SPI_SETDESKWALLPAPER = 20, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE = 0x03
    let wide: Vec<u16> = image.as_os_str().encode_wide().chain(once(0)).collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0x01 | 0x02),
        )
        .map_err(|e| format!("设置壁纸失败: {e:?}"))?;
    }
    Ok(())
}
