use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSecureMode {
    Auto,
    True,
    False,
}

impl CookieSecureMode {
    pub fn from_env_str(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Self::True,
            "false" | "0" | "no" => Self::False,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub cookie_secure: CookieSecureMode,
    pub trust_proxy: bool,
    pub app_username: Option<String>,
    pub app_password: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let data_dir = PathBuf::from(env::var("DATA_DIR").unwrap_or_else(|_| "./data".to_string()));
        let static_dir =
            PathBuf::from(env::var("STATIC_DIR").unwrap_or_else(|_| "../client/dist".to_string()));
        let cookie_secure = env::var("COOKIE_SECURE")
            .map(|v| CookieSecureMode::from_env_str(&v))
            .unwrap_or(CookieSecureMode::Auto);
        let trust_proxy = env::var("TRUST_PROXY")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"));

        let app_username = env::var("APP_USERNAME")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let app_password = env::var("APP_PASSWORD")
            .ok()
            .filter(|s| !s.is_empty());

        Self {
            host,
            port,
            data_dir,
            static_dir,
            cookie_secure,
            trust_proxy,
            app_username,
            app_password,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("breaker-panel.db")
    }

    pub fn uploads_dir(&self) -> PathBuf {
        self.data_dir.join("uploads")
    }
}
