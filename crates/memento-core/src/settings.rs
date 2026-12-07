use crate::db::Db;
use crate::error::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub default_preset_id: i64,
    /// Auto-start the next phase when one finishes naturally.
    pub auto_start_next: bool,
    pub notifications_enabled: bool,
    pub reminder_lead_min: i64,
    pub weekly_reminder: bool,
    /// Local hour (0-23) of the Saturday recap reminder.
    pub weekly_reminder_hour: i64,
    /// Local UTC offset in minutes, refreshed by the UI at launch (needed to place the Saturday reminder).
    pub tz_offset_min: i64,
    /// "system" | "light" | "dark"
    pub theme: String,
}

impl Db {
    pub fn get_settings(&self) -> Result<Settings> {
        let s = |k: &str| self.get_setting(k).ok().flatten();
        let b = |k: &str, d: bool| s(k).map(|v| v == "1").unwrap_or(d);
        let n = |k: &str, d: i64| s(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        Ok(Settings {
            default_preset_id: n("default_preset_id", 1),
            auto_start_next: b("auto_start_next", false),
            notifications_enabled: b("notifications_enabled", true),
            reminder_lead_min: n("reminder_lead_min", 10),
            weekly_reminder: b("weekly_reminder", true),
            weekly_reminder_hour: n("weekly_reminder_hour", 10),
            tz_offset_min: n("tz_offset_min", 0),
            theme: s("theme").unwrap_or_else(|| "system".into()),
        })
    }

    pub fn update_settings(&self, v: &Settings) -> Result<Settings> {
        self.atomic(|| {
            let bs = |b: bool| if b { "1" } else { "0" };
            self.get_preset(v.default_preset_id)?; // must exist
            self.set_setting("default_preset_id", &v.default_preset_id.to_string())?;
            self.set_setting("auto_start_next", bs(v.auto_start_next))?;
            self.set_setting("notifications_enabled", bs(v.notifications_enabled))?;
            self.set_setting("reminder_lead_min", &v.reminder_lead_min.clamp(0, 240).to_string())?;
            self.set_setting("weekly_reminder", bs(v.weekly_reminder))?;
            self.set_setting("weekly_reminder_hour", &v.weekly_reminder_hour.clamp(0, 23).to_string())?;
            self.set_setting("tz_offset_min", &v.tz_offset_min.to_string())?;
            self.set_setting("theme", &v.theme)?;
            self.get_settings()
        })
    }

    pub fn set_tz_offset(&self, minutes: i64) -> Result<()> {
        self.set_setting("tz_offset_min", &minutes.to_string())
    }
}
