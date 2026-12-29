//! Ядро трекера відключень світла: модель даних, парсер, обчислення статусу,
//! сповіщення, порівняння графіків та клієнти Львівобленерго, Тернопільобленерго і ДТЕК.
//!
//! Усі часи в графіках — київські (naive), тому для "зараз" використовуйте [`now_kyiv`].

pub mod api;
pub mod coe;
pub mod dtek;
pub mod hoe;
pub mod moe;
pub mod roe;
pub mod zoe;
pub mod ztoe;
pub mod model;
pub mod notify;
pub mod parse;
pub mod status;
pub mod toe;

pub use model::{
    fmt_hm, fmt_intervals, fmt_intervals_or, is_group, is_selectable_group, DaySchedule, Interval, DEFAULT_GROUPS, TEST_GROUP,
};
pub use status::{compute_status, outages_for_group, status_from_outages, Outage, PowerState, Status};

use chrono::{NaiveDateTime, Utc};

/// Поточний час за Києвом (без часової зони).
pub fn now_kyiv() -> NaiveDateTime {
    Utc::now().with_timezone(&chrono_tz::Europe::Kyiv).naive_local()
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("мережева помилка: {0}")]
    Http(#[from] reqwest::Error),
    #[error("не вдалося розібрати графік: {0}")]
    Parse(String),
    #[error("сервер повернув порожню відповідь")]
    Empty,
    #[error("{0}")]
    Config(String),
}

pub type Result<T> = std::result::Result<T, Error>;
