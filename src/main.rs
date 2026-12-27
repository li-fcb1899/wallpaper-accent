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

mod autostart;
mod color;
mod config;
mod wallpaper;

use crate::config::Config;
use my_programs::log;
use rand::{RngExt, rng};
use std::path::PathBuf;
use std::process::exit;
use std::thread::sleep;
use std::time::Duration;

// ---------------------------------------------------------------- 主流程

fn run_once(cfg: &Config, images: &[PathBuf]) -> Result<(), String> {
    if !cfg.no_wallpaper {
        let image = images[rng().random_range(0..images.len())].clone();
        wallpaper::set(&image)?;
        log::info(format!("壁纸已切换：{}", image.display()));
    }
    if !cfg.no_accent {
        color::set_accent_color(&cfg)?;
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
            autostart::install().map(|_| "已添加开机自启（重启或重新登录后生效）")
        } else {
            autostart::uninstall().map(|_| "已移除开机自启")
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

    log::init(&cfg.log_path);
    log::info(format!(
        "程序启动，图片目录：{}，间隔：{} 秒",
        cfg.folder.display(),
        cfg.interval
    ));

    // 图片列表启动时扫描一次并缓存（与原脚本行为一致）
    let images = match wallpaper::collect_images(&cfg.folder, cfg.recurse) {
        Ok(v) => v,
        Err(e) => {
            log::error(e);
            exit(1);
        }
    };

    loop {
        if let Err(e) = run_once(&cfg, &images) {
            log::error(format!("切换失败：{e}"));
        }
        if cfg.once {
            break;
        }
        sleep(Duration::from_secs(cfg.interval));
    }
}
