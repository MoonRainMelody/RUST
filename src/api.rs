//! RESTful API 接口模块
//!
//! 实现HTTP API端点：
//! - 质因数分解API
//! - 健康检查端点
//! - 统计信息端点
//! - Prometheus指标端点

use crate::cache::Cache;
use crate::config::ServerConfig;
use crate::error::{ApiError, ApiResult};
use crate::factorization::FactorizationResult;
use crate::metrics::MetricsCollector;
use crate::scheduler::{RequestGuard, TaskScheduler};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use num_bigint::BigUint;
use num_traits::Zero;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tower::ServiceBuilder;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing::info;

/// API服务状态
#[derive(Clone)]
pub struct ApiState {
    pub cache: Arc<dyn Cache>,
    pub scheduler: Arc<TaskScheduler>,
    pub metrics: Arc<MetricsCollector>,
}

/// 分解请求
#[derive(Debug, Deserialize)]
pub struct FactorizeRequest {
    /// 要分解的数字（字符串格式）
    pub number: String,
}

/// 分解响应
#[derive(Debug, Serialize)]
pub struct FactorizeResponse {
    /// 原始数字
    pub number: String,
    /// 分解状态："prime" 或 "composite"
    pub status: String,
    /// 质因数列表（仅合数）
    pub factors: Option<Vec<String>>,
    /// 是否来自缓存
    pub cached: bool,
    /// 处理时间（毫秒）
    pub duration_ms: u64,
    /// 数字位数
    pub digits: usize,
}

/// 健康检查响应
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub uptime_seconds: u64,
    pub version: String,
    pub timestamp: u64,
}

/// 统计响应
#[derive(Debug, Serialize)]
pub struct StatsResponse {
    pub uptime_seconds: u64,
    pub cache: CacheStats,
    pub scheduler: SchedulerStats,
    pub system: SystemStats,
}

/// 缓存统计
#[derive(Debug, Serialize)]
pub struct CacheStats {
    pub hit_rate: f64,
    pub hot_size: usize,
    pub cold_size: usize,
    pub total_size: usize,
}

/// 调度器统计
#[derive(Debug, Serialize)]
pub struct SchedulerStats {
    pub active_requests: usize,
    pub total_requests: usize,
    pub search_threads: usize,
    pub mining_threads: usize,
    pub total_cores: usize,
}

/// 系统统计
#[derive(Debug, Serialize)]
pub struct SystemStats {
    pub cpu_cores: usize,
    pub uptime_seconds: u64,
}

/// 查询参数
#[derive(Debug, Deserialize)]
pub struct StatsQuery {
    /// 是否包含详细信息
    pub detailed: Option<bool>,
}

/// 创建API路由
pub fn create_router(
    state: ApiState,
    _config: ServerConfig,
) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_headers(Any)
        .allow_methods(Any);

    Router::new()
        .route("/", get(root))
        .route("/api/v1/factorize", post(factorize_handler))
        .route("/health", get(health_handler))
        .route("/health/", get(health_handler))
        .route("/stats", get(stats_handler))
        .route("/stats/", get(stats_handler))
        .route("/metrics", get(metrics_handler))
        .route("/metrics/", get(metrics_handler))
        .layer(
            ServiceBuilder::new()
                .layer(TraceLayer::new_for_http())
                .layer(cors)
                .into_inner(),
        )
        .with_state(state)
}

/// 根路径处理器
async fn root() -> &'static str {
    r#"
Factorization Service API

Available endpoints:
- POST /api/v1/factorize  - Factorize a number
- GET  /health            - Health check
- GET  /stats             - Service statistics
- GET  /metrics           - Prometheus metrics

Example:
curl -X POST http://localhost:8080/api/v1/factorize \
  -H "Content-Type: application/json" \
  -d '{"number": "12345678901234567890"}'
"#
}

/// 质因数分解处理器
async fn factorize_handler(
    State(state): State<ApiState>,
    Json(request): Json<FactorizeRequest>,
) -> ApiResult<Json<FactorizeResponse>> {
    // 检查是否应该接受新请求
    if !state.scheduler.should_accept_request() {
        return Err(ApiError::ServiceUnavailable("Server is overloaded".to_string()));
    }

    // 创建请求守护
    let _guard = RequestGuard::new(&state.scheduler);

    // 解析数字
    let number = parse_big_uint(&request.number)?;

    // 验证数字大小（限制为10^1000，即1000位）
    let max_digits = 1000;
    if number.to_radix_be(10).len() > max_digits {
        return Err(ApiError::NumberTooLarge { max: max_digits });
    }

    let digits = number.to_radix_be(10).len();

    // 首先检查缓存
    let start_time = std::time::Instant::now();

    if let Some(cached_factors) = state.cache.get(&number) {
        let duration = start_time.elapsed();

        state.metrics.record_factorization_request(digits, true, duration);

            let number_str = request.number.clone();
        let response = FactorizeResponse {
            number: number_str.clone(),
            status: if cached_factors.len() == 1 && cached_factors[0] == number {
                "prime".to_string()
            } else {
                "composite".to_string()
            },
            factors: Some(cached_factors.iter().map(|f| f.to_string()).collect()),
            cached: true,
            duration_ms: duration.as_millis() as u64,
            digits,
        };

        info!("Cache hit for number: {} ({})", number_str, format_duration(duration));
        return Ok(Json(response));
    }

    // 缓存未命中，执行分解
    let number_clone = number.clone();
    let (result, duration) = tokio::task::spawn_blocking(move || {
        crate::factorization::factorize(&number_clone)
    })
    .await
    .map_err(|_| ApiError::InternalError("Task join error".to_string()))?;

    let total_duration = start_time.elapsed();

    // 将结果存入缓存（如果成本足够高）
    state.cache.insert(number, result.factors(), duration);

    state.metrics.record_factorization_request(digits, false, total_duration);

    let request_number = request.number.clone();
    let response = match result {
        FactorizationResult::Prime => FactorizeResponse {
            number: request_number.clone(),
            status: "prime".to_string(),
            factors: None,
            cached: false,
            duration_ms: total_duration.as_millis() as u64,
            digits,
        },
        FactorizationResult::Composite(factors) => FactorizeResponse {
            number: request_number.clone(),
            status: "composite".to_string(),
            factors: Some(factors.iter().map(|f| f.to_string()).collect()),
            cached: false,
            duration_ms: total_duration.as_millis() as u64,
            digits,
        },
    };

    info!("Factorized {} in {} ({})",
          request_number,
          format_duration(total_duration),
          if response.cached { "cached" } else { "computed" });

    Ok(Json(response))
}

/// 健康检查处理器
async fn health_handler(State(state): State<ApiState>) -> Json<HealthResponse> {
    let uptime = state.metrics.get_uptime();

    Json(HealthResponse {
        status: "healthy".to_string(),
        uptime_seconds: uptime.as_secs(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    })
}

/// 统计信息处理器
async fn stats_handler(
    State(state): State<ApiState>,
    Query(_query): Query<StatsQuery>,
) -> Json<StatsResponse> {
    let uptime = state.metrics.get_uptime();
    let cache_stats = state.cache.stats();
    let scheduler_stats = state.scheduler.get_stats();

    let cache = CacheStats {
        hit_rate: cache_stats.hit_rate,
        hot_size: cache_stats.hot_size,
        cold_size: cache_stats.cold_size,
        total_size: cache_stats.hot_size + cache_stats.cold_size,
    };

    let scheduler = SchedulerStats {
        active_requests: scheduler_stats.active_requests,
        total_requests: scheduler_stats.total_requests,
        search_threads: scheduler_stats.search_threads,
        mining_threads: scheduler_stats.mining_threads,
        total_cores: scheduler_stats.total_cores,
    };

    let system = SystemStats {
        cpu_cores: scheduler_stats.total_cores,
        uptime_seconds: uptime.as_secs(),
    };

    Json(StatsResponse {
        uptime_seconds: uptime.as_secs(),
        cache,
        scheduler,
        system,
    })
}

/// Prometheus指标处理器
async fn metrics_handler() -> (StatusCode, String) {
    match std::env::var("RUST_LOG") {
        Ok(_) => {
            let metrics_text = crate::metrics::MetricsCollector::export_prometheus_metrics();
            (StatusCode::OK, metrics_text)
        }
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Metrics collection is disabled".to_string(),
        ),
    }
}

/// 解析大整数
fn parse_big_uint(s: &str) -> Result<BigUint, ApiError> {
    // 移除空白字符
    let s = s.trim();

    if s.is_empty() {
        return Err(ApiError::InvalidFormat("Empty number string".to_string()));
    }

    // 尝试解析为不同进制
    let number = if s.starts_with("0x") || s.starts_with("0X") {
        BigUint::parse_bytes(&s[2..].as_bytes(), 16)
            .ok_or_else(|| ApiError::InvalidFormat("Invalid hexadecimal number".to_string()))?
    } else if s.starts_with("0b") || s.starts_with("0B") {
        BigUint::parse_bytes(&s[2..].as_bytes(), 2)
            .ok_or_else(|| ApiError::InvalidFormat("Invalid binary number".to_string()))?
    } else if s.starts_with("0o") || s.starts_with("0O") {
        BigUint::parse_bytes(&s[2..].as_bytes(), 8)
            .ok_or_else(|| ApiError::InvalidFormat("Invalid octal number".to_string()))?
    } else {
        // 移除前导零
        let clean_s = s.trim_start_matches('0');
        if clean_s.is_empty() {
            BigUint::zero()
        } else {
            BigUint::parse_bytes(clean_s.as_bytes(), 10)
                .ok_or_else(|| ApiError::InvalidFormat("Invalid decimal number".to_string()))?
        }
    };

    // 验证不为零（零不能分解）
    if number.is_zero() {
        return Err(ApiError::InvalidFormat("Zero cannot be factorized".to_string()));
    }

    Ok(number)
}

/// 格式化持续时间
fn format_duration(duration: std::time::Duration) -> String {
    if duration.as_secs() > 0 {
        format!("{}.{:03}s", duration.as_secs(), duration.subsec_millis())
    } else {
        format!("{}ms", duration.as_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::SimpleCache;
    use crate::config::ThreadingConfig;

    #[test]
    fn test_parse_big_uint() {
        // 测试十进制
        assert_eq!(parse_big_uint("123").unwrap(), BigUint::from(123u32));
        assert_eq!(parse_big_uint("0").unwrap(), BigUint::zero());
        assert_eq!(parse_big_uint("00123").unwrap(), BigUint::from(123u32));

        // 测试十六进制
        assert_eq!(parse_big_uint("0x7B").unwrap(), BigUint::from(123u32));
        assert_eq!(parse_big_uint("0X7b").unwrap(), BigUint::from(123u32));

        // 测试二进制
        assert_eq!(parse_big_uint("0b1111011").unwrap(), BigUint::from(123u32));

        // 测试八进制
        assert_eq!(parse_big_uint("0o173").unwrap(), BigUint::from(123u32));

        // 测试错误情况
        assert!(parse_big_uint("").is_err());
        assert!(parse_big_uint("abc").is_err());
        assert!(parse_big_uint("0xG1").is_err());
        assert!(parse_big_uint("0b102").is_err());
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(std::time::Duration::from_millis(500)), "500ms");
        assert_eq!(format_duration(std::time::Duration::from_millis(0)), "0ms");
        assert_eq!(
            format_duration(std::time::Duration::new(5, 123_000_000)),
            "5.123s"
        );
    }

    #[test]
    fn test_factorize_request_serialization() {
        let request = FactorizeRequest {
            number: "123456".to_string(),
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("123456"));
    }

    #[test]
    fn test_factorize_response_serialization() {
        let response = FactorizeResponse {
            number: "123".to_string(),
            status: "composite".to_string(),
            factors: Some(vec!["3".to_string(), "41".to_string()]),
            cached: false,
            duration_ms: 100,
            digits: 3,
        };

        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("123"));
        assert!(json.contains("composite"));
        assert!(json.contains("3"));
        assert!(json.contains("41"));
        assert!(json.contains("100"));
    }

    #[test]
    fn test_health_response_serialization() {
        let response = HealthResponse {
            status: "healthy".to_string(),
            uptime_seconds: 3600,
            version: "0.1.0".to_string(),
            timestamp: 1640995200,
        };

        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("healthy"));
        assert!(json.contains("3600"));
        assert!(json.contains("0.1.0"));
    }

    #[test]
    fn test_stats_response_serialization() {
        let response = StatsResponse {
            uptime_seconds: 7200,
            cache: CacheStats {
                hit_rate: 0.85,
                hot_size: 100,
                cold_size: 200,
                total_size: 300,
            },
            scheduler: SchedulerStats {
                active_requests: 5,
                total_requests: 1000,
                search_threads: 3,
                mining_threads: 1,
                total_cores: 4,
            },
            system: SystemStats {
                cpu_cores: 4,
                uptime_seconds: 7200,
            },
        };

        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("7200"));
        assert!(json.contains("0.85"));
        assert!(json.contains("300"));
        assert!(json.contains("1000"));
        assert!(json.contains("4"));
    }

    #[tokio::test]
    async fn test_api_state_creation() {
        let cache = Arc::new(SimpleCache::new(100));
        let scheduler = Arc::new(TaskScheduler::new(ThreadingConfig::default()));
        let metrics = Arc::new(MetricsCollector::new());

        let state = ApiState {
            cache,
            scheduler,
            metrics,
        };

        // 状态应该是可以克隆的
        let _state_clone = state.clone();
    }
}