use crate::settings::Settings;
use chrono::{DateTime, NaiveDateTime, Utc};
use crate::settings::Region;
use outage_core::api::{City, Client};
use outage_core::dtek::DtekClient;
use outage_core::coe::CoeClient;
use outage_core::hoe::HoeClient;
use outage_core::moe::MoeClient;
use outage_core::roe::RoeClient;
use outage_core::zoe::ZoeClient;
use outage_core::ztoe::ZtoeClient;
use outage_core::toe::ToeClient;
use outage_core::notify::Notified;
use outage_core::{DaySchedule, Outage};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use tokio::sync::Notify;

/// Блокування без паніки при «отруєному» м'ютексі.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default, Clone)]
pub struct FetchInfo {
    pub last_attempt: Option<DateTime<Utc>>,
    pub last_ok: Option<DateTime<Utc>>,
    /// Київський час останньої вдалої перевірки (для показу в UI).
    pub last_ok_kyiv: Option<NaiveDateTime>,
    pub error: Option<String>,
}

pub struct AppState {
    pub dir: PathBuf,
    pub client: Client,
    pub toe: ToeClient,
    pub dtek: DtekClient,
    pub ztoe: ZtoeClient,
    pub zoe: ZoeClient,
    pub coe: CoeClient,
    pub moe: MoeClient,
    pub roe: RoeClient,
    pub hoe: HoeClient,
    pub settings: Mutex<Settings>,
    pub schedules: Mutex<Vec<DaySchedule>>,
    pub notified: Mutex<Notified>,
    pub fetch: Mutex<FetchInfo>,
    pub cities: Mutex<HashMap<Region, Vec<City>>>,
    /// Відключення тестової групи (створюється при першому розрахунку після вибору групи).
    pub test_run: Mutex<Option<Outage>>,
    /// Попередній стан живлення ("on"/"off") — щоб сповіщати лише про зміну.
    pub last_power: Mutex<Option<String>>,
    /// Остання виставлена в трей пара (стан, підказка) — щоб не міняти іконку без потреби.
    pub last_tray: Mutex<Option<(String, String)>>,
    /// Позачергова перевірка графіка (кнопка «Оновити», збереження налаштувань).
    pub force_fetch: AtomicBool,
    /// Будить цикл у engine.
    pub wake: Notify,
}

impl AppState {
    pub fn load(dir: PathBuf) -> Result<Self, outage_core::Error> {
        let settings: Settings = read_json(&dir.join("settings.json")).unwrap_or_default();
        let schedules: Vec<DaySchedule> = read_json(&dir.join("schedules.json")).unwrap_or_default();
        Ok(Self {
            client: Client::new()?,
            toe: ToeClient::new()?,
            dtek: DtekClient::new()?,
            ztoe: ZtoeClient::new()?,
            zoe: ZoeClient::new()?,
            coe: CoeClient::new()?,
            moe: MoeClient::new()?,
            roe: RoeClient::new()?,
            hoe: HoeClient::new()?,
            dir,
            settings: Mutex::new(settings),
            schedules: Mutex::new(schedules),
            notified: Mutex::new(Notified::new()),
            fetch: Mutex::new(FetchInfo::default()),
            cities: Mutex::new(HashMap::new()),
            test_run: Mutex::new(None),
            last_power: Mutex::new(None),
            last_tray: Mutex::new(None),
            force_fetch: AtomicBool::new(false),
            wake: Notify::new(),
        })
    }

    pub fn save_settings(&self) {
        write_json(&self.dir.join("settings.json"), &*lock(&self.settings));
    }

    pub fn save_schedules(&self) {
        write_json(&self.dir.join("schedules.json"), &*lock(&self.schedules));
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) {
    // пишемо через тимчасовий файл, щоб обрив живлення не залишив зіпсований JSON
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(value) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}
