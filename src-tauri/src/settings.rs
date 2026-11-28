//! 设置：%APPDATA%\GlassSpeaker\settings.json，只存用户的选择。

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 玻璃透明度，百分比（20/40/60/80）
    pub transparency: u8,
    /// 玻璃颜色预设，对应前端 glass.css 里的 data-color
    pub color: String,
    pub on_top: bool,
    /// 上次选的手机；None 表示用第一台已配对的
    pub device: Option<String>,
    /// 窗口左上角坐标，None 表示用配置里的默认位置（屏幕居中）
    pub pos: Option<[i32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { transparency: 20, color: "graphite".into(), on_top: false, device: None, pos: None }
    }
}

fn path() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("GlassSpeaker").join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Self = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.transparency = s.transparency.min(80);
        s
    }

    /// 先写临时文件再改名，避免写一半断电留下坏文件。
    pub fn save(&self) {
        let target = path();
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(target.parent().unwrap_or(&target))?;
            let tmp = target.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            std::fs::rename(&tmp, &target)
        })();
        if let Err(error) = result {
            tracing::warn!(%error, "cannot save settings");
        }
    }
}

/// 全局设置，改完立刻落盘并返回新值。
pub struct Store(pub Mutex<Settings>, Mutex<Instant>);

impl Store {
    pub fn new(s: Settings) -> Self {
        Self(Mutex::new(s), Mutex::new(Instant::now()))
    }

    pub fn get(&self) -> Settings {
        self.0.lock().unwrap().clone()
    }

    pub fn edit(&self, f: impl FnOnce(&mut Settings)) -> Settings {
        let mut g = self.0.lock().unwrap();
        f(&mut g);
        g.save();
        g.clone()
    }

    /// 拖动窗口时会被高频调用：先只记在内存里，隔一段时间才真正写盘。
    pub fn set_pos(&self, x: i32, y: i32) {
        let mut g = self.0.lock().unwrap();
        if g.pos == Some([x, y]) {
            return;
        }
        g.pos = Some([x, y]);
        let mut last = self.1.lock().unwrap();
        if last.elapsed() >= Duration::from_millis(700) {
            *last = Instant::now();
            g.save();
        }
    }

    /// 退出前把最后的位置补写进去。
    pub fn flush(&self) {
        self.0.lock().unwrap().save();
    }
}
