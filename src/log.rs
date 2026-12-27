use chrono::Local;
use std::fs::{File, OpenOptions, create_dir_all, rename};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 单个日志文件最大字节数，达到后触发轮转
const LOG_MAX_BYTES: u64 = 1024 * 1024; // 1 MB

/// 进程内唯一的日志状态：路径 + 复用句柄 + 已写字节数
struct LogState {
    path: PathBuf,
    file: Option<File>,
    written: u64,
}

static LOG_STATE: OnceLock<Mutex<LogState>> = OnceLock::new();

/// 设置全局日志文件路径并确保其父目录存在。
/// 应在程序启动时调用一次；日志文件唯一，后续写入复用此路径。
pub fn init(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = create_dir_all(parent);
    }
    if let Err(_) = LOG_STATE.set(Mutex::new(LogState {
        path: path.to_path_buf(),
        file: None,
        written: 0,
    })) {
        eprintln!("日志已初始化，无法重复初始化");
    }
}

/// 归档文件路径：在扩展名前插入 ".old"（仅保留 1 个归档）
fn log_archive_path(path: &Path) -> PathBuf {
    let mut archive = path.to_path_buf();
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(ext)) => {
            let mut name = stem.to_os_string();
            name.push(".old.");
            name.push(ext);
            archive.set_file_name(name);
        }
        (Some(stem), None) => {
            let mut name = stem.to_os_string();
            name.push(".old");
            archive.set_file_name(name);
        }
        _ => {}
    }
    archive
}

/// 日志级别
#[derive(Clone, Copy)]
enum Level {
    Info,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Error => "ERROR",
        }
    }
}

/// 按指定级别写入一行日志：[时间] [级别] 消息
fn write_with_level(level: Level, msg: impl AsRef<str>) {
    let line = format!(
        "[{}] [{}] {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level.as_str(),
        msg.as_ref()
    );

    if let Err(error) = write_line(&line) {
        eprintln!("写日志失败: {error}");
    }
}

/// 向复用的句柄追加一行；超限时先轮转（关闭句柄 → 重命名为归档 → 重开新文件）。
fn write_line(line: &str) -> Result<()> {
    let Some(state) = LOG_STATE.get() else {
        return Err(Error::new(ErrorKind::NotConnected, "日志未初始化"));
    };
    let mut s = state.lock().unwrap_or_else(|p| p.into_inner());

    // 用内存计数代替每次 stat
    let need_rotate = s.file.is_some() && s.written + line.len() as u64 > LOG_MAX_BYTES;

    if need_rotate {
        s.file = None; // Windows 下 rename 前必须关句柄
        if let Err(e) = rename(&s.path, log_archive_path(&s.path)) {
            eprintln!("日志轮转失败，继续写原文件: {e}");
        }
    }

    if s.file.is_none() {
        let file = OpenOptions::new().create(true).append(true).open(&s.path)?;
        s.written = file.metadata()?.len(); // 只在打开时 stat 一次
        s.file = Some(file);
    }

    let file = s.file.as_mut().expect("句柄已就绪");
    file.write_all(line.as_bytes())?;
    s.written += line.len() as u64;
    Ok(())
}

pub fn info(msg: impl AsRef<str>) {
    write_with_level(Level::Info, msg);
}

pub fn error(msg: impl AsRef<str>) {
    write_with_level(Level::Error, msg);
}
