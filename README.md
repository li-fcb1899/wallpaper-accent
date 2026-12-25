# wallpaper-accent

定时随机切换 Windows 桌面壁纸 + 系统强调色（Rust 版，替代原 PowerShell 脚本）。

## 构建

需要 Windows 上的 Rust 工具链：https://rustup.rs

```powershell
cd wallpaper-accent
cargo build --release
# 产物：target\release\wallpaper-accent.exe
```

## 使用

```powershell
# 基本用法（默认 60 秒、D:\WallPaper）
.\wallpaper-accent.exe

# 自定义参数
.\wallpaper-accent.exe --interval 300 --folder "D:\Pictures\Wallpaper" --recurse

# 常用开关
.\wallpaper-accent.exe --once                    # 只换一次
.\wallpaper-accent.exe --no-accent               # 只换壁纸
.\wallpaper-accent.exe --no-wallpaper            # 只换主题色
.\wallpaper-accent.exe --fully-random-color      # 完全随机 RGB（默认 HSL 采样更耐看）
.\wallpaper-accent.exe   --install               # 注册开机自启后退出
.\wallpaper-accent.exe   --uninstall             # 取消开机自启后退出
```

## 与原 PowerShell 脚本的对应关系

| 功能 | 原脚本 | 本程序 |
|---|---|---|
| 强调色 DWORD | 0xFFBBGGRR（修复后） | 0xFF00_0000 \| B<<16 \| G<<8 \| R |
| AccentPalette | 8 槽位梯度 | 同参数生成 |
| AutoColorization | 修正到 Themes\Personalize | 同 |
| 壁纸填充 | WallpaperStyle=10 | 同 + SystemParametersInfoW |
| 主题广播 | WM_SETTINGCHANGE 等三条 | 同 |
| 图片缓存 | 一次性缓存路径 | 同 |
