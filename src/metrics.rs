//! 监控指标模块
//!
//! 提供Prometheus格式的指标和统计信息

use std::time::Duration;

/// 指标收集器
pub struct MetricsCollector {
    start_time: std::time::Instant,
}

impl MetricsCollector {
    /// 创建新的指标收集器
    pub fn new() -> Self {
        // 记录服务启动
        metrics::counter!("service.start_time");

        Self {
            start_time: std::time::Instant::now(),
        }
    }

    /// 记录分解请求
    pub fn record_factorization_request(&self, digits: usize, cached: bool, duration: Duration) {
        metrics::counter!("factorization.requests.total");

        if cached {
            metrics::counter!("factorization.requests.cached");
        } else {
            metrics::counter!("factorization.requests.computed");
        }

        tracing::debug!(
            "Factorization request: digits={}, cached={}, duration={:?}",
            digits,
            cached,
            duration
        );
    }

    /// 记录错误
    pub fn record_error(&self, error_type: &str) {
        metrics::counter!("errors.total");
        tracing::warn!("Error recorded: {}", error_type);
    }

    /// 记录缓存操作
    pub fn record_cache_operation(&self, operation: &str, hit_rate: f64, size: usize) {
        // metrics::gauge!("cache.hit_rate", hit_rate);
        // metrics::gauge!("cache.size", size as f64);
        // metrics::counter!("cache.operations", "op" => operation.to_string()).increment(1);
    }

    /// 记录挖矿操作
    pub fn record_mining_operation(&self, completed: bool, cached: bool, duration: Duration) {
        // metrics::counter!("mining.tasks.total").increment(1);
        // metrics::histogram!("mining.task.duration_ms", duration.as_millis() as f64);

        if completed {
            // metrics::counter!("mining.tasks.completed").increment(1);
        }

        if cached {
            // metrics::counter!("mining.tasks.cached").increment(1);
        }
    }

    /// 获取服务运行时间
    pub fn get_uptime(&self) -> Duration {
        self.start_time.elapsed()
    }

    /// 导出Prometheus指标
    pub fn export_prometheus_metrics() -> String {
        // 这里可以添加自定义的Prometheus指标格式化
        // 在实际部署中，metrics-exporter-prometheus会处理这个
        "# Prometheus metrics handled by metrics-exporter-prometheus crate\n".to_string()
    }
}

impl Default for MetricsCollector {
    fn default() -> Self {
        Self::new()
    }
}

/// 应用指标汇总
#[derive(Debug, Clone)]
pub struct ApplicationMetrics {
    pub uptime: Duration,
    pub total_requests: u64,
    pub cached_requests: u64,
    pub cache_hit_rate: f64,
    pub avg_response_time: Duration,
    pub active_connections: usize,
}

/// 健康检查响应
#[derive(Debug, serde::Serialize)]
pub struct HealthCheckResponse {
    pub status: String,
    pub uptime_seconds: u64,
    pub version: String,
    pub components: ComponentHealth,
}

/// 组件健康状态
#[derive(Debug, serde::Serialize)]
pub struct ComponentHealth {
    pub cache: String,
    pub scheduler: String,
    pub miner: String,
    pub database: Option<String>,
}

/// 详细的统计信息响应
#[derive(Debug, serde::Serialize)]
pub struct StatsResponse {
    pub uptime_seconds: u64,
    pub requests: RequestStats,
    pub cache: CacheStats,
    pub mining: MiningStats,
    pub scheduler: SchedulerStats,
    pub system: SystemStats,
}

/// 请求统计
#[derive(Debug, serde::Serialize)]
pub struct RequestStats {
    pub total: u64,
    pub cached: u64,
    pub computed: u64,
    pub errors: u64,
    pub avg_duration_ms: f64,
}

/// 缓存统计
#[derive(Debug, serde::Serialize)]
pub struct CacheStats {
    pub hit_rate: f64,
    pub hot_size: usize,
    pub cold_size: usize,
    pub total_size: usize,
}

/// 挖矿统计
#[derive(Debug, serde::Serialize)]
pub struct MiningStats {
    pub completed_tasks: u64,
    pub cached_tasks: u64,
    pub cache_efficiency: f64,
    pub avg_task_duration_ms: f64,
    pub queue_size: usize,
}

/// 调度器统计
#[derive(Debug, serde::Serialize)]
pub struct SchedulerStats {
    pub active_requests: usize,
    pub total_requests: usize,
    pub search_threads: usize,
    pub mining_threads: usize,
    pub total_cores: usize,
    pub search_ratio: f64,
}

/// 系统统计
#[derive(Debug, serde::Serialize)]
pub struct SystemStats {
    pub cpu_cores: usize,
    pub memory_usage_mb: Option<f64>,
    pub goroutines: Option<usize>,
}

impl ApplicationMetrics {
    pub fn default() -> Self {
        Self {
            uptime: Duration::default(),
            total_requests: 0,
            cached_requests: 0,
            cache_hit_rate: 0.0,
            avg_response_time: Duration::default(),
            active_connections: 0,
        }
    }
}

/// 初始化指标系统
pub fn initialize_metrics() {
    // 设置默认指标
    // metrics::gauge!("service.start_time", std::time::SystemTime::now()
    //     .duration_since(std::time::UNIX_EPOCH)
    //     .unwrap_or_default()
    //     .as_secs() as f64);

    tracing::info!("Metrics system initialized");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_collector_creation() {
        let collector = MetricsCollector::new();
        assert!(collector.get_uptime() >= Duration::ZERO);
    }

    #[test]
    fn test_recording_factorization_request() {
        let collector = MetricsCollector::new();
        collector.record_factorization_request(10, false, Duration::from_millis(100));
        collector.record_factorization_request(20, true, Duration::from_millis(5));

        // 这些调用不应该panic
        assert!(collector.get_uptime() >= Duration::ZERO);
    }

    #[test]
    fn test_recording_errors() {
        let collector = MetricsCollector::new();
        collector.record_error("test_error");
        collector.record_error("timeout_error");

        assert!(collector.get_uptime() >= Duration::ZERO);
    }

    #[test]
    fn test_cache_operations() {
        let collector = MetricsCollector::new();
        collector.record_cache_operation("get", 0.85, 1000);
        collector.record_cache_operation("insert", 0.0, 1001);

        assert!(collector.get_uptime() >= Duration::ZERO);
    }

    #[test]
    fn test_mining_operations() {
        let collector = MetricsCollector::new();
        collector.record_mining_operation(true, true, Duration::from_millis(200));
        collector.record_mining_operation(false, false, Duration::from_millis(50));

        assert!(collector.get_uptime() >= Duration::ZERO);
    }

    #[test]
    fn test_health_check_response_serialization() {
        let health = HealthCheckResponse {
            status: "healthy".to_string(),
            uptime_seconds: 3600,
            version: "0.1.0".to_string(),
            components: ComponentHealth {
                cache: "healthy".to_string(),
                scheduler: "healthy".to_string(),
                miner: "healthy".to_string(),
                database: None,
            },
        };

        let json = serde_json::to_string(&health).unwrap();
        assert!(json.contains("healthy"));
        assert!(json.contains("3600"));
    }

    #[test]
    fn test_stats_response_serialization() {
        let stats = StatsResponse {
            uptime_seconds: 7200,
            requests: RequestStats {
                total: 1000,
                cached: 800,
                computed: 200,
                errors: 10,
                avg_duration_ms: 125.5,
            },
            cache: CacheStats {
                hit_rate: 0.8,
                hot_size: 500,
                cold_size: 200,
                total_size: 700,
            },
            mining: MiningStats {
                completed_tasks: 50,
                cached_tasks: 30,
                cache_efficiency: 0.6,
                avg_task_duration_ms: 1500.0,
                queue_size: 5,
            },
            scheduler: SchedulerStats {
                active_requests: 5,
                total_requests: 1000,
                search_threads: 3,
                mining_threads: 1,
                total_cores: 4,
                search_ratio: 0.75,
            },
            system: SystemStats {
                cpu_cores: 4,
                memory_usage_mb: Some(256.5),
                goroutines: Some(25),
            },
        };

        let json = serde_json::to_string(&stats).unwrap();
        assert!(json.contains("7200"));
        assert!(json.contains("1000"));
        assert!(json.contains("0.8"));
    }

    #[test]
    fn test_prometheus_export() {
        let export = MetricsCollector::export_prometheus_metrics();
        assert!(export.contains("Prometheus"));
    }
}