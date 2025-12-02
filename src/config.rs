//! 配置管理模块
//!
//! 处理服务配置，包括：
//! - 服务器配置
//! - 缓存配置
//! - 线程配置
//! - 挖矿配置

use serde::{Deserialize, Serialize};
use std::num::NonZeroUsize;

/// 主配置结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    /// 服务器配置
    pub server: ServerConfig,
    /// 缓存配置
    pub caching: CachingConfig,
    /// 线程配置
    pub threads: ThreadingConfig,
    /// 挖矿配置
    pub mining: MiningConfig,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            caching: CachingConfig::default(),
            threads: ThreadingConfig::default(),
            mining: MiningConfig::default(),
        }
    }
}

impl ServiceConfig {
    /// 从文件加载配置
    pub fn from_file<P: AsRef<std::path::Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let config: ServiceConfig = toml::from_str(&content)?;
        Ok(config)
    }

    /// 从环境变量加载配置（覆盖文件配置）
    pub fn load_with_env_override(self) -> Self {
        let mut config = self;

        // 服务器配置覆盖
        if let Ok(port) = std::env::var("FACTORIZATION_PORT") {
            if let Ok(port) = port.parse() {
                config.server.port = port;
            }
        }

        if let Ok(host) = std::env::var("FACTORIZATION_HOST") {
            config.server.host = host;
        }

        // 缓存配置覆盖
        if let Ok(cost_threshold) = std::env::var("FACTORIZATION_CACHE_THRESHOLD_MS") {
            if let Ok(threshold) = cost_threshold.parse() {
                config.caching.cost_threshold_ms = threshold;
            }
        }

        // 线程配置覆盖
        if let Ok(total_cores) = std::env::var("FACTORIZATION_TOTAL_CORES") {
            if let Ok(cores) = total_cores.parse() {
                config.threads.total_cores = cores;
            }
        }

        // 挖矿配置覆盖
        if let Ok(enabled) = std::env::var("FACTORIZATION_MINING_ENABLED") {
            config.mining.enabled = enabled.parse().unwrap_or(true);
        }

        config
    }

    /// 验证配置
    pub fn validate(&self) -> Result<(), String> {
        // 验证服务器配置
        if self.server.port == 0 {
            return Err("Server port cannot be 0".to_string());
        }

        if self.server.max_request_size_mb == 0 {
            return Err("Max request size must be > 0".to_string());
        }

        // 验证缓存配置
        if self.caching.cost_threshold_ms == 0 {
            return Err("Cache cost threshold must be > 0".to_string());
        }

        if self.caching.max_hot_entries == 0 {
            return Err("Max hot entries must be > 0".to_string());
        }

        // 验证线程配置
        if self.threads.rebalance_interval_sec == 0 {
            return Err("Rebalance interval must be > 0".to_string());
        }

        // 验证挖矿配置
        if self.mining.enabled && self.mining.initial_tasks == 0 {
            return Err("Initial mining tasks must be > 0 when mining is enabled".to_string());
        }

        Ok(())
    }
}

/// 服务器配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    /// 监听地址
    pub host: String,
    /// 监听端口
    pub port: u16,
    /// 最大请求大小（MB）
    pub max_request_size_mb: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
            max_request_size_mb: 10,
        }
    }
}

/// 缓存配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachingConfig {
    /// 缓存成本阈值（毫秒）
    pub cost_threshold_ms: u64,
    /// 最大热点数据条目数
    pub max_hot_entries: usize,
    /// 数据提升间隔（秒）
    pub promotion_interval_sec: u64,
}

impl Default for CachingConfig {
    fn default() -> Self {
        Self {
            cost_threshold_ms: 100,
            max_hot_entries: 10000,
            promotion_interval_sec: 300,
        }
    }
}

/// 线程配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadingConfig {
    /// 总核心数（0=自动检测）
    pub total_cores: usize,
    /// 初始搜索线程比例
    pub initial_search_ratio: f64,
    /// 重平衡间隔（秒）
    pub rebalance_interval_sec: u64,
}

impl Default for ThreadingConfig {
    fn default() -> Self {
        Self {
            total_cores: 0, // 自动检测
            initial_search_ratio: 0.3,
            rebalance_interval_sec: 5,
        }
    }
}

impl ThreadingConfig {
    /// 获取实际核心数
    pub fn get_total_cores(&self) -> usize {
        if self.total_cores == 0 {
            std::thread::available_parallelism()
                .map(NonZeroUsize::get)
                .unwrap_or(4)
        } else {
            self.total_cores
        }
    }

    /// 获取初始搜索线程数
    pub fn get_initial_search_threads(&self) -> usize {
        let total = self.get_total_cores();
        (total as f64 * self.initial_search_ratio).ceil() as usize
    }

    /// 获取初始挖矿线程数
    pub fn get_initial_mining_threads(&self) -> usize {
        let total = self.get_total_cores();
        total - self.get_initial_search_threads()
    }
}

/// 挖矿配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiningConfig {
    /// 是否启用挖矿
    pub enabled: bool,
    /// 初始任务数量
    pub initial_tasks: usize,
    /// 任务生成间隔（秒）
    pub task_generation_interval_sec: u64,
    /// 最大数字位数
    pub max_number_digits: usize,
    /// 挖矿超时（秒）
    pub task_timeout_sec: u64,
}

impl Default for MiningConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            initial_tasks: 100,
            task_generation_interval_sec: 10,
            max_number_digits: 100,
            task_timeout_sec: 300,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_default_config() {
        let config = ServiceConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.caching.cost_threshold_ms, 100);
        assert!(config.mining.enabled);
    }

    #[test]
    fn test_config_validation() {
        let mut config = ServiceConfig::default();

        // 测试无效端口
        config.server.port = 0;
        assert!(config.validate().is_err());

        // 测试无效缓存阈值
        config.server.port = 8080;
        config.caching.cost_threshold_ms = 0;
        assert!(config.validate().is_err());

        // 测试无效挖矿配置
        config.caching.cost_threshold_ms = 100;
        config.mining.enabled = true;
        config.mining.initial_tasks = 0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn test_thread_config() {
        let config = ThreadingConfig::default();

        // 测试核心数获取
        let total_cores = config.get_total_cores();
        assert!(total_cores > 0);

        let search_threads = config.get_initial_search_threads();
        let mining_threads = config.get_initial_mining_threads();

        assert_eq!(total_cores, search_threads + mining_threads);
        assert!(search_threads > 0);
        assert!(mining_threads >= 0);
    }

    #[test]
    fn test_from_file() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test_config.toml");

        let config_content = r#"
[server]
host = "127.0.0.1"
port = 9090
max_request_size_mb = 20

[caching]
cost_threshold_ms = 200
max_hot_entries = 20000
promotion_interval_sec = 600

[threads]
total_cores = 8
initial_search_ratio = 0.4
rebalance_interval_sec = 10

[mining]
enabled = false
initial_tasks = 50
task_generation_interval_sec = 15
max_number_digits = 200
task_timeout_sec = 600
"#;

        fs::write(&file_path, config_content).unwrap();

        let config = ServiceConfig::from_file(&file_path).unwrap();
        assert_eq!(config.server.port, 9090);
        assert_eq!(config.caching.cost_threshold_ms, 200);
        assert!(!config.mining.enabled);
        assert_eq!(config.threads.total_cores, 8);
    }

    #[test]
    fn test_env_override() {
        let config = ServiceConfig::default();

        // 设置环境变量
        std::env::set_var("FACTORIZATION_PORT", "9999");
        std::env::set_var("FACTORIZATION_HOST", "127.0.0.1");
        std::env::set_var("FACTORIZATION_CACHE_THRESHOLD_MS", "500");

        let overridden = config.load_with_env_override();

        assert_eq!(overridden.server.port, 9999);
        assert_eq!(overridden.server.host, "127.0.0.1");
        assert_eq!(overridden.caching.cost_threshold_ms, 500);

        // 清理环境变量
        std::env::remove_var("FACTORIZATION_PORT");
        std::env::remove_var("FACTORIZATION_HOST");
        std::env::remove_var("FACTORIZATION_CACHE_THRESHOLD_MS");
    }
}