//! A2DP 接收：手机作音源，电脑作蓝牙音箱（Windows 10 2004+ 的 AudioPlaybackConnection）。

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Media::Audio::{
    AudioPlaybackConnection, AudioPlaybackConnectionOpenResultStatus as OpenStatus,
    AudioPlaybackConnectionState,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{HSTRING, IInspectable, Ref};

#[derive(Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    #[default]
    Idle,
    Connecting,
    Connected,
}

#[derive(Default)]
struct Inner {
    link: Link,
    /// 每次用户点击加一；旧的连接尝试和事件回调发现代数变了就作废。
    generation: u64,
    conn: Option<AudioPlaybackConnection>,
    device: Option<String>,
}

pub struct A2dp {
    app: AppHandle,
    inner: Mutex<Inner>,
}

impl A2dp {
    pub fn new(app: AppHandle, device: Option<String>) -> Arc<Self> {
        let me = Arc::new(Self { app, inner: Mutex::new(Inner { device, ..Default::default() }) });
        let m = Arc::clone(&me);
        thread::spawn(move || meter_loop(m));
        me
    }

    /// 换一台手机：正连着就先断开，再按新设备重连。
    pub fn use_device(self: &Arc<Self>, id: Option<String>) {
        let active = {
            let mut g = self.inner.lock().unwrap();
            if g.device == id {
                return;
            }
            g.device = id;
            g.link != Link::Idle
        };
        if active {
            self.disconnect();
            self.toggle();
        }
    }

    pub fn link(&self) -> Link {
        self.inner.lock().unwrap().link
    }

    fn set_link(&self, g: &mut Inner, link: Link) {
        g.link = link;
        let _ = self.app.emit("link", link);
        crate::tray::set_state(&self.app, link != Link::Idle);
    }

    pub fn toggle(self: &Arc<Self>) {
        let mut g = self.inner.lock().unwrap();
        if g.link != Link::Idle {
            drop(g);
            return self.disconnect();
        }
        g.generation += 1;
        let (generation, device) = (g.generation, g.device.clone());
        self.set_link(&mut g, Link::Connecting);
        drop(g);
        let me = Arc::clone(self);
        thread::spawn(move || me.run(device, generation, &[0]));
    }

    /// 释放链路，手机会立刻可以连回蓝牙耳机。
    pub fn disconnect(&self) {
        let mut g = self.inner.lock().unwrap();
        g.generation += 1;
        let conn = g.conn.take();
        self.set_link(&mut g, Link::Idle);
        drop(g);
        if let Some(c) = conn {
            let _ = c.Close();
            tracing::info!("disconnected");
        }
    }

    fn run(self: &Arc<Self>, device: Option<String>, generation: u64, delays_ms: &[u64]) {
        for &ms in delays_ms {
            thread::sleep(Duration::from_millis(ms));
            if self.inner.lock().unwrap().generation != generation {
                return;
            }
            let Some(id) = device.clone().or_else(first_device) else {
                tracing::warn!("no paired A2DP source");
                break;
            };
            match self.open(&id, generation) {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) => tracing::warn!("open failed: {e}"),
            }
        }
        let mut g = self.inner.lock().unwrap();
        if g.generation == generation {
            self.set_link(&mut g, Link::Idle);
            let _ = self.app.emit("fail", ());
        }
    }

    fn open(self: &Arc<Self>, id: &str, generation: u64) -> windows::core::Result<bool> {
        let conn = AudioPlaybackConnection::TryCreateFromId(&HSTRING::from(id))?;
        let weak = Arc::downgrade(self);
        conn.StateChanged(&TypedEventHandler::<AudioPlaybackConnection, IInspectable>::new(
            move |c: Ref<AudioPlaybackConnection>, _| {
                if let (Some(me), Some(c)) = (weak.upgrade(), c.as_ref()) {
                    if c.State()? == AudioPlaybackConnectionState::Closed {
                        me.on_closed(generation);
                    }
                }
                Ok(())
            },
        ))?;
        conn.Start()?;
        let status = conn.Open()?.Status()?;
        if status != OpenStatus::Success {
            tracing::warn!(?status, "open rejected");
            let _ = conn.Close();
            return Ok(false);
        }
        let mut g = self.inner.lock().unwrap();
        if g.generation != generation {
            drop(g);
            let _ = conn.Close();
            return Ok(true);
        }
        g.device = Some(id.to_owned());
        g.conn = Some(conn);
        self.set_link(&mut g, Link::Connected);
        tracing::info!("connected");
        Ok(true)
    }

    /// 意外断开（手机关蓝牙、走远）时重连 3 次。
    fn on_closed(self: &Arc<Self>, generation: u64) {
        let mut g = self.inner.lock().unwrap();
        if g.generation != generation || g.link != Link::Connected {
            return;
        }
        g.conn = None;
        let device = g.device.clone();
        self.set_link(&mut g, Link::Connecting);
        drop(g);
        tracing::info!("link lost, reconnecting");
        let me = Arc::clone(self);
        thread::spawn(move || me.run(device, generation, &[2500, 5000, 7500]));
    }
}

/// 已配对的音源手机，(设备 ID, 名字)。排队托盘菜单用。
pub fn devices() -> Vec<(String, String)> {
    (|| -> windows::core::Result<Vec<(String, String)>> {
        let selector = AudioPlaybackConnection::GetDeviceSelector()?;
        let list = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
        Ok(list
            .into_iter()
            .filter_map(|d| Some((d.Id().ok()?.to_string(), d.Name().ok()?.to_string())))
            .collect())
    })()
    .unwrap_or_default()
}

fn first_device() -> Option<String> {
    devices().into_iter().next().map(|d| d.0)
}

fn open_meter() -> windows::core::Result<IAudioMeterInformation> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        en.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

/// 每 50ms 读一次默认输出设备的峰值推给前端。读的是电脑整体输出，不只手机。
fn meter_loop(me: Arc<A2dp>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (mut meter, mut age, mut level) = (None::<IAudioMeterInformation>, 0u32, 0f32);
    loop {
        thread::sleep(Duration::from_millis(50));
        let mut next = 0.0;
        if me.link() == Link::Connected {
            age += 1;
            // 每 5 秒重建一次，跟上默认设备切换
            if meter.is_none() || age >= 100 {
                meter = open_meter().ok();
                age = 0;
            }
            let peak = meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0);
            next = peak.max(level * 0.86);
            if next < 0.004 {
                next = 0.0;
            }
        } else {
            meter = None;
        }
        if next != level {
            level = next;
            let _ = me.app.emit("level", level);
        }
    }
}
