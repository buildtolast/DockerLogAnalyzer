use clap::Parser;
use serde::Serialize;
use std::collections::HashSet;

/// Docker Log Analyzer — Docker container log aggregation & analytics dashboard
#[derive(Parser, Clone, Debug)]
#[command(name = "dla", version, about)]
pub struct AppConfig {
    /// Directory to watch for log files
    #[arg(long, env = "LOG_DIR", default_value = "./logs")]
    pub log_dir: String,

    /// MongoDB connection string
    #[arg(long, env = "MONGODB_URI", default_value = "mongodb://localhost:27017")]
    pub mongodb_uri: String,

    /// MongoDB database name
    #[arg(long, env = "MONGODB_DATABASE", default_value = "docker_log_analyzer")]
    pub mongodb_database: String,

    /// Analytics recomputation interval in seconds
    #[arg(long, env = "POLL_INTERVAL_SECS", default_value_t = 10)]
    pub poll_interval_secs: u64,

    /// Auto-delete logs older than N days (0 = no retention)
    #[arg(long, env = "LOG_RETENTION_DAYS", default_value_t = 30)]
    pub log_retention_days: u64,

    /// Anthropic API key for optional AI summaries
    #[arg(long, env = "ANTHROPIC_API_KEY")]
    pub anthropic_api_key: Option<String>,

    /// Claude model for AI summaries (e.g., claude-haiku-4-20250514, claude-sonnet-4-20250514)
    #[arg(long, env = "ANTHROPIC_MODEL", default_value = "claude-sonnet-4-20250514")]
    pub anthropic_model: String,

    /// Server bind host
    #[arg(long, env = "SERVER_HOST", default_value = "0.0.0.0")]
    pub server_host: String,

    /// Server bind port
    #[arg(long, env = "SERVER_PORT", default_value_t = 8080)]
    pub server_port: u16,

    /// Log level (trace, debug, info, warn, error)
    #[arg(long, env = "RUST_LOG", default_value = "info")]
    pub log_level: String,

    /// Container names to include (comma-separated). If empty, all log files are included.
    #[arg(long, env = "CONTAINERS", value_delimiter = ',')]
    pub containers: Vec<String>,

    /// Docker label filter for container auto-discovery (e.g., "app=myservice")
    #[arg(long, env = "DOCKER_LABEL_FILTER")]
    pub docker_label_filter: Option<String>,

    /// Docker daemon URI override (default: auto-detect local socket)
    #[arg(long, env = "DOCKER_HOST")]
    pub docker_host: Option<String>,

    /// Application MongoDB URI (for running explain plans against the app's database)
    #[arg(long, env = "APP_MONGO_URI")]
    pub app_mongo_uri: Option<String>,

    /// Application MongoDB database name (for explain plans)
    #[arg(long, env = "APP_MONGO_DATABASE")]
    pub app_mongo_database: Option<String>,

    /// Application title displayed in the header
    #[arg(long, env = "APP_TITLE", default_value = "Docker Log Analyzer")]
    pub app_title: String,
}

impl AppConfig {
    pub fn from_args_and_env() -> Self {
        let config = AppConfig::parse();
        config.validate();
        config
    }

    fn validate(&self) {
        if self.poll_interval_secs == 0 {
            panic!("POLL_INTERVAL_SECS must be > 0");
        }
        if self.server_port == 0 {
            panic!("SERVER_PORT must be > 0");
        }
        // Validate log_dir exists or can be created
        let log_path = std::path::Path::new(&self.log_dir);
        if !log_path.exists() {
            std::fs::create_dir_all(log_path)
                .unwrap_or_else(|e| panic!("Cannot create log directory '{}': {}", self.log_dir, e));
        }
    }

    /// Returns safe config subset (no API key or credentials)
    pub fn safe_subset(&self) -> SafeConfig {
        SafeConfig {
            log_dir: self.log_dir.clone(),
            mongodb_database: self.mongodb_database.clone(),
            poll_interval_secs: self.poll_interval_secs,
            log_retention_days: self.log_retention_days,
            ai_available: self.anthropic_api_key.is_some(),
            server_host: self.server_host.clone(),
            server_port: self.server_port,
            containers: self.containers.clone(),
            docker_label_filter: self.docker_label_filter.clone(),
            app_mongo_configured: self.app_mongo_uri.is_some(),
            app_title: self.app_title.clone(),
        }
    }

    /// Returns the set of allowed container names (empty = all allowed)
    pub fn container_filter(&self) -> HashSet<String> {
        self.containers.iter().cloned().collect()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SafeConfig {
    pub log_dir: String,
    pub mongodb_database: String,
    pub poll_interval_secs: u64,
    pub log_retention_days: u64,
    pub ai_available: bool,
    pub server_host: String,
    pub server_port: u16,
    pub containers: Vec<String>,
    pub docker_label_filter: Option<String>,
    pub app_mongo_configured: bool,
    pub app_title: String,
}
