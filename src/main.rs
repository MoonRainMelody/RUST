//! 质因数分解服务主程序
//!
//! 高性能的质因数分解网络服务，提供以下功能：
//! - RESTful API接口
//! - 智能缓存系统
//! - 动态负载均衡
//! - 预计算挖矿系统
//! - 监控和指标收集

use anyhow::Result;
use axum::Router;
use factorization_service::{
    api::{create_router, ApiState},
    config::ServiceConfig,
    metrics::MetricsCollector,
    FactorizationService,
};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower::ServiceBuilder;
use tower_http::{
    compression::CompressionLayer,
    trace::TraceLayer,
};
use tracing::{info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    // 初始化日志系统
    init_logging();

    // 加载配置
    let config = load_config()?;

    // 验证配置
    config.validate()
        .map_err(|e| anyhow::anyhow!("Configuration validation failed: {}", e))?;

    info!("Starting Factorization Service v{}", env!("CARGO_PKG_VERSION"));
    info!("Configuration loaded: {:?}", config);

    // 指标系统通过MetricsCollector::new()自动初始化

    // 创建核心服务
    let service = FactorizationService::new(config.clone());

    // 注意：缓存维护任务将在SmartCache内部启动

    // 启动任务调度器监控
    let scheduler = service.scheduler();
    let scheduler_clone = scheduler.clone();
    tokio::spawn(async move {
        scheduler_clone.start_monitoring().await;
    });

    // 启动挖矿系统
    if config.mining.enabled {
        info!("Mining system enabled in configuration");
        // 注意：挖矿系统将在Miner内部自动启动
    }

    // 创建API状态
    let api_state = ApiState {
        cache: service.cache(),
        scheduler: service.scheduler(),
        metrics: Arc::new(MetricsCollector::new()),
    };

    // 创建路由
    let app = create_router(api_state, config.server.clone());

    // 启动服务器
    start_server(app, &config).await?;

    Ok(())
}

/// 初始化日志系统
fn init_logging() {
    // 从环境变量读取日志级别
    let log_level = std::env::var("RUST_LOG")
        .unwrap_or_else(|_| "factorization_service=info,tower_http=info".to_string());

    // 创建过滤器
    let filter = tracing_subscriber::EnvFilter::try_new(&log_level)
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));

    // 创建订阅者
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .init();

    info!("Logging initialized with level: {}", log_level);
}

/// 加载配置
fn load_config() -> Result<ServiceConfig> {
    // 1. 加载默认配置
    let mut config = ServiceConfig::default();

    // 2. 尝试从配置文件加载
    if let Ok(config_path) = std::env::var("FACTORIZATION_CONFIG") {
        info!("Loading configuration from: {}", config_path);
        match ServiceConfig::from_file(&config_path) {
            Ok(file_config) => {
                config = file_config;
                info!("Configuration loaded from file successfully");
            }
            Err(e) => {
                warn!("Failed to load config from file '{}': {}, using defaults", config_path, e);
            }
        }
    } else {
        info!("No configuration file specified, using environment variables and defaults");
    }

    // 3. 应用环境变量覆盖
    config = config.load_with_env_override();

    Ok(config)
}

/// 启动HTTP服务器
async fn start_server(app: Router, config: &ServiceConfig) -> Result<()> {
    let addr = format!("{}:{}", config.server.host, config.server.port);
    let socket_addr: SocketAddr = addr.parse()?;

    info!("Starting HTTP server on {}", socket_addr);

    // 应用中间件
    let app = app.layer(
        ServiceBuilder::new()
            .layer(TraceLayer::new_for_http())
            .layer(CompressionLayer::new()),
    );

    // 创建TCP监听器
    let listener = TcpListener::bind(&socket_addr).await?;

    info!("Server listening on http://{}", socket_addr);
    info!("Available endpoints:");
    info!("  GET  /                              - API information");
    info!("  POST /api/v1/factorize             - Factorize a number");
    info!("  GET  /health                        - Health check");
    info!("  GET  /stats                         - Service statistics");
    info!("  GET  /metrics                       - Prometheus metrics");
    info!("");
    info!("Example usage:");
    info!("  curl -X POST http://localhost:{}/api/v1/factorize \\",
          config.server.port);
    info!("    -H 'Content-Type: application/json' \\");
    info!("    -d '{{\"number\": \"12345678901234567890\"}}'");

    // 启动服务器
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    info!("Server shutdown complete");

    Ok(())
}

/// 优雅关闭信号处理
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            info!("Received Ctrl+C, starting graceful shutdown");
        },
        _ = terminate => {
            info!("Received terminate signal, starting graceful shutdown");
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_default_config() {
        let config = load_config().unwrap();
        assert!(config.server.port > 0);
        assert!(config.caching.cost_threshold_ms > 0);
    }

    #[tokio::test]
    async fn test_service_creation() {
        let config = ServiceConfig::default();
        let service = FactorizationService::new(config);

        // 验证服务组件创建成功
        assert!(service.cache().should_cache(std::time::Duration::from_millis(100)));
    }

    #[tokio::test]
    async fn test_api_state_creation() {
        let config = ServiceConfig::default();
        let service = FactorizationService::new(config);

        let api_state = ApiState {
            cache: service.cache(),
            scheduler: service.scheduler(),
            metrics: Arc::new(MetricsCollector::new()),
        };

        // 状态应该是可以克隆的
        let _state_clone = api_state.clone();
    }

    #[test]
    fn test_logging_initialization() {
        init_logging();
        // 如果没有panic，说明日志初始化成功
    }

    #[tokio::test]
    async fn test_shutdown_signal() {
        // 创建一个超时来避免无限等待
        tokio::select! {
            _ = shutdown_signal() => {
                // 不应该立即返回
                panic!("shutdown_signal should wait for signal");
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(10)) => {
                // 超时是预期的
            }
        }
    }

    #[test]
    fn test_config_environment_override() {
        // 设置环境变量
        std::env::set_var("FACTORIZATION_PORT", "9999");
        std::env::set_var("FACTORIZATION_HOST", "127.0.0.1");

        let config = load_config().unwrap();

        assert_eq!(config.server.port, 9999);
        assert_eq!(config.server.host, "127.0.0.1");

        // 清理环境变量
        std::env::remove_var("FACTORIZATION_PORT");
        std::env::remove_var("FACTORIZATION_HOST");
    }
}
