use crate::config::Config;
use my_programs::log;
use rand::{RngExt, rng};
use std::borrow::Cow;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_DWMCOLORIZATIONCOLORCHANGED,
    WM_SETTINGCHANGE, WM_THEMECHANGED,
};
use windows::core::{PCWSTR, w};
use winreg::enums::{HKEY_CURRENT_USER, REG_BINARY};
use winreg::{RegKey, RegValue};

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
pub(crate) fn set_accent_color(cfg: &Config) -> Result<(), String> {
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
    log::info(format!(
        "主题色已切换：RGB({r},{g},{b}) COLORREF=0x{colorref:08X}"
    ));
    Ok(())
}
