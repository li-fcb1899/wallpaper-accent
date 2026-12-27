//!开机自启
use std::env::{args, current_exe};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

pub(crate) fn install() -> Result<(), String> {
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

pub(crate) fn uninstall() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("打开 Run 键失败: {e}"))?;
    let _ = run.delete_value("wallpaper-accent"); // 不存在也不算错
    Ok(())
}
