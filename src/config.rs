//!配置
use std::env::args;
use std::path::PathBuf;

pub(crate) struct Config {
    pub(crate) interval: u64,
    pub(crate) folder: PathBuf,
    pub(crate) log_path: PathBuf,
    pub(crate) recurse: bool,
    pub(crate) once: bool,
    pub(crate) no_accent: bool,
    pub(crate) no_wallpaper: bool,
    pub(crate) fully_random: bool,
    pub(crate) install: bool,
    pub(crate) uninstall: bool,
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
    pub(crate) fn parse() -> Result<Config, String> {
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
