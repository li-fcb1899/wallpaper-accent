//! wallpaper-accent
//! 定时随机切换桌面壁纸 + 系统强调色（Windows 10/11）
//!
//! 用法:
//!   wallpaper-accent.exe [选项]
//!
//! 选项:
//!   --interval <秒>        切换间隔，默认 60
//!   --folder <路径>        壁纸目录，默认 D:\WallPaper
//!   --log <路径>           日志文件，默认 C:\Users\ASUS\data\log\random-wallpaper.log
//!   --recurse              递归扫描子目录
//!   --once                 只切换一次后退出
//!   --no-accent            不换强调色
//!   --no-wallpaper         不换壁纸
//!   --fully-random-color   完全随机 RGB（默认 HSL 采样，颜色更耐看）
//!   --install              注册开机自启后退出
//!   --uninstall            取消开机自启后退出
// release 构建编译为 Windows GUI 子系统，启动时不弹控制台黑窗口；
// debug 构建保留控制台，方便查看 println!/eprintln! 输出调试
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use chrono::Local;
use core::ffi::c_void;
use rand::{RngExt, rng};
use std::borrow::Cow;
use std::env::{args, current_exe};
use std::fs::{OpenOptions, create_dir_all, metadata, read_dir, remove_file, rename};
use std::io::Write;
use std::iter::once;
use std::os::windows::prelude::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SPI_SETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SendMessageTimeoutW, SystemParametersInfoW, WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE,
    WM_THEMECHANGED,
};
use windows::core::{PCWSTR, w};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

const IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "bmp", "gif", "webp"];

// ---------------------------------------------------------------- 配置

struct Config {
    interval: u64,
    folder: PathBuf,
    log_path: PathBuf,
    recurse: bool,
    once: bool,
    no_accent: bool,
    no_wallpaper: bool,
    fully_random: bool,
    install: bool,
    uninstall: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            interval: 60,
            folder: PathBuf::from(r"D:\WallPaper"),
            log_path: PathBuf::from(r"C:\Users\ASUS\data\log\random-wallpaper.log"),
            recurse: false,
            once: false,
            no_accent: false,
            no_wallpaper: false,
            fully_random: false,
            install: false,
            uninstall: false,
        }
    }
}

impl Config {
    fn parse() -> Result<Config, String> {
        let mut cfg = Config::default();
        let args: Vec<String> = args().skip(1).collect();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--interval" => {
                    i += 1;
                    cfg.interval = args
                        .get(i)
                        .and_then(|s| s.parse().ok())
                        .ok_or("--interval 需要正整数")?;
                }
                "--folder" => {
                    i += 1;
                    cfg.folder = PathBuf::from(args.get(i).ok_or("--folder 需要路径")?);
                }
                "--log" => {
                    i += 1;
                    cfg.log_path = PathBuf::from(args.get(i).ok_or("--log 需要路径")?);
                }
                "--recurse" => cfg.recurse = true,
                "--once" => cfg.once = true,
                "--no-accent" => cfg.no_accent = true,
                "--no-wallpaper" => cfg.no_wallpaper = true,
                "--fully-random-color" => cfg.fully_random = true,
                "--install" => cfg.install = true,
                "--uninstall" => cfg.uninstall = true,
                other => return Err(format!("未知参数: {other}")),
            }
            i += 1;
        }
        if cfg.interval == 0 {
            return Err("--interval 必须大于 0".into());
        }
        Ok(cfg)
    }
}

// ---------------------------------------------------------------- 日志

/// 单个日志文件最大字节数，达到后触发轮转
const LOG_MAX_BYTES: u64 = 1024 * 1024; // 1 MB

/// 归档文件路径：在扩展名前插入 ".1"（仅保留 1 个归档）
/// 例如 random-wallpaper.log -> random-wallpaper.1.log
fn log_archive_path(path: &Path) -> PathBuf {
    let mut archive = path.to_path_buf();
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(ext)) => {
            let mut name = stem.to_os_string();
            name.push(".1.");
            name.push(ext);
            archive.set_file_name(name);
        }
        (Some(stem), None) => {
            let mut name = stem.to_os_string();
            name.push(".1");
            archive.set_file_name(name);
        }
        _ => {}
    }
    archive
}

/// 写入前检查：若当前文件大小 + 新行长度超过上限，则先轮转
/// （删除旧归档 -> 当前文件重命名为归档 -> 后续写入生成新文件）
fn rotate_log_if_needed(path: &Path, new_line_len: usize) {
    let current_size = match metadata(path) {
        Ok(m) => m.len(),
        Err(_) => return, // 文件尚不存在，无需轮转
    };
    if current_size + new_line_len as u64 <= LOG_MAX_BYTES {
        return;
    }
    let archive = log_archive_path(path);
    let _ = remove_file(&archive); // 覆盖旧归档
    let _ = rename(path, &archive); // 当前文件转为归档
}

fn log(path: &Path, msg: &str) {
    let line = format!("[{}] {}", Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
    println!("{line}");
    if let Some(parent) = path.parent() {
        let _ = create_dir_all(parent);
    }
    // writeln! 会在行尾追加一个 '\n'，故计算写入长度时 +1
    rotate_log_if_needed(&path, line.len() + 1);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

// ---------------------------------------------------------------- 主题广播

fn broadcast_theme_change() {
    let messages: [(u32, PCWSTR); 3] = [
        (WM_SETTINGCHANGE, w!("ImmersiveColorSet")),
        (WM_THEMECHANGED, PCWSTR::null()),
        (WM_DWMCOLORIZATIONCOLORCHANGED, PCWSTR::null()),
    ];
    unsafe {
        let mut result = 0usize;
        for (msg, lparam) in messages {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                msg,
                WPARAM(0),
                LPARAM(lparam.0 as isize),
                SMTO_ABORTIFHUNG,
                5000,
                Some(&mut result),
            );
        }
    }
}

// ---------------------------------------------------------------- 颜色

/// HSL -> RGB，h∈[0,360)，s/l∈[0,1]
fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

fn random_rgb(fully_random: bool) -> (u8, u8, u8) {
    let mut rng = rng();
    if fully_random {
        (rng.random(), rng.random(), rng.random())
    } else {
        let h = rng.random_range(0.0..360.0);
        let s = rng.random_range(0.55..0.86);
        let l = rng.random_range(0.45..0.66);
        hsl_to_rgb(h, s, l)
    }
}

/// t>=0 向白插值，t<0 向黑插值，返回 BGR+0 四字节
fn scale_bgr(r: u8, g: u8, b: u8, t: f64) -> [u8; 4] {
    let f = |c: u8| -> u8 {
        let v = if t >= 0.0 {
            c as f64 + (255.0 - c as f64) * t
        } else {
            c as f64 * (1.0 + t)
        };
        v.round() as u8
    };
    [f(b), f(g), f(r), 0]
}

/// 写强调色：AccentColorMenu / StartColorMenu (0xFFBBGGRR) + AccentPalette 32 字节
fn set_accent_color(cfg: &Config) -> Result<(), String> {
    let (r, g, b) = random_rgb(cfg.fully_random);
    // u32 无符号，0xFF000000 天然合法——没有 PowerShell 那种字面量溢出坑
    let colorref: u32 = 0xFF00_0000 | ((b as u32) << 16) | ((g as u32) << 8) | r as u32;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    // 关闭"自动从背景取色"（正确路径是 Themes\Personalize）
    hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .map_err(|e| format!("打开 Personalize 失败: {e}"))?
        .0
        .set_value("AutoColorization", &0u32)
        .map_err(|e| format!("写 AutoColorization 失败: {e}"))?;

    let (accent, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent")
        .map_err(|e| format!("打开 Accent 失败: {e}"))?;

    accent
        .set_value("AccentColorMenu", &colorref)
        .map_err(|e| format!("写 AccentColorMenu 失败: {e}"))?;
    accent
        .set_value("StartColorMenu", &colorref)
        .map_err(|e| format!("写 StartColorMenu 失败: {e}"))?;

    // 32 字节 AccentPalette：8 槽位 BGR 梯度
    let mut palette: Vec<u8> = Vec::with_capacity(32);
    for t in [0.72, 0.42, 0.18] {
        palette.extend_from_slice(&scale_bgr(r, g, b, t));
    }
    palette.extend_from_slice(&[b, g, r, 0]); // 槽4: 主强调色
    for t in [-0.15, -0.38, -0.56] {
        palette.extend_from_slice(&scale_bgr(r, g, b, t));
    }
    palette.extend_from_slice(&[0x69, 0x79, 0x7E, 0]); // 槽8: 中性灰

    accent
        .set_raw_value(
            "AccentPalette",
            &RegValue {
                bytes: Cow::Owned(palette),
                vtype: REG_BINARY,
            },
        )
        .map_err(|e| format!("写 AccentPalette 失败: {e}"))?;

    broadcast_theme_change();
    log(
        &cfg.log_path,
        format!("主题色已切换：RGB({r},{g},{b}) COLORREF=0x{colorref:08X}").as_str(),
    );
    Ok(())
}

// ---------------------------------------------------------------- 壁纸

fn collect_images(folder: &Path, recurse: bool) -> Result<Vec<PathBuf>, String> {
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

fn set_wallpaper(image: &Path) -> Result<(), String> {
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

// ---------------------------------------------------------------- 开机自启

fn install_autostart() -> Result<(), String> {
    let exe = current_exe().map_err(|e| format!("获取自身路径失败: {e}"))?;
    // 自身路径带引号 + 除 --install/--uninstall 外的参数，使 --interval/--folder 等也被持久化
    let mut parts = vec![format!("\"{}\"", exe.display())];
    for a in args().skip(1) {
        if a != "--install" && a != "--uninstall" {
            parts.push(a);
        }
    }
    let cmd = parts.join(" ");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("打开 Run 键失败: {e}"))?;
    run.set_value("wallpaper-accent", &cmd)
        .map_err(|e| format!("写入自启动项失败: {e}"))?;
    Ok(())
}

fn uninstall_autostart() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("打开 Run 键失败: {e}"))?;
    let _ = run.delete_value("wallpaper-accent"); // 不存在也不算错
    Ok(())
}

// ---------------------------------------------------------------- 主流程

fn run_once(cfg: &Config, images: &[PathBuf]) -> Result<(), String> {
    if !cfg.no_wallpaper {
        let image = images[rng().random_range(0..images.len())].clone();
        set_wallpaper(&image)?;
        log(&cfg.log_path, &format!("壁纸已切换：{}", image.display()));
    }
    if !cfg.no_accent {
        set_accent_color(&cfg)?;
    }
    Ok(())
}

fn main() {
    let cfg = match Config::parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("参数错误: {e}");
            exit(1);
        }
    };

    // --install / --uninstall：完成后立即退出，不进入切换循环
    if cfg.install || cfg.uninstall {
        let res = if cfg.install {
            install_autostart().map(|_| "已添加开机自启（重启或重新登录后生效）")
        } else {
            uninstall_autostart().map(|_| "已移除开机自启")
        };
        match res {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("{e}");
                exit(1);
            }
        }
        return;
    }

    log(
        &cfg.log_path,
        &format!(
            "程序启动，图片目录：{}，间隔：{} 秒",
            cfg.folder.display(),
            cfg.interval
        ),
    );

    // 图片列表启动时扫描一次并缓存（与原脚本行为一致）
    let images = match collect_images(&cfg.folder, cfg.recurse) {
        Ok(v) => v,
        Err(e) => {
            log(&cfg.log_path, &e);
            exit(1);
        }
    };

    loop {
        if let Err(e) = run_once(&cfg, &images) {
            log(&cfg.log_path, &format!("切换失败：{e}"));
        }
        if cfg.once {
            break;
        }
        sleep(Duration::from_secs(cfg.interval));
    }
}
