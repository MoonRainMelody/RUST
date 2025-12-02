//! 高性能质因数分解网络服务
//!
//! 本服务提供以下功能：
//! - 大整数质因数分解
//! - 智能缓存系统
//! - 动态负载均衡
//! - 并发请求处理
//! - 预计算挖矿系统

pub mod factorization;
pub mod cache;
pub mod scheduler;
pub mod miner;
pub mod api;
pub mod config;
pub mod error;
pub mod metrics;

// 重新导出主要类型
pub use factorization::{factorize, FactorizationResult};
pub use cache::{Cache, SmartCache};
pub use scheduler::TaskScheduler;
pub use miner::Miner;
pub use config::ServiceConfig;
pub use error::{ApiError, ServiceError};

use std::sync::Arc;
use tokio::sync::RwLock;

/// 服务主结构
pub struct FactorizationService {
    cache: Arc<dyn Cache>,
    scheduler: Arc<TaskScheduler>,
    miner: Arc<RwLock<Miner>>,
}

impl FactorizationService {
    /// 创建新的服务实例
    pub fn new(config: ServiceConfig) -> Self {
        let cache = Arc::new(SmartCache::new(config.caching.clone()));
        let scheduler = Arc::new(TaskScheduler::new(config.threads.clone()));
        let miner = Arc::new(RwLock::new(Miner::new(
            cache.clone(),
            config.mining.clone(),
        )));

        Self {
            cache,
            scheduler,
            miner,
        }
    }

    /// 获取缓存引用
    pub fn cache(&self) -> Arc<dyn Cache> {
        self.cache.clone()
    }

    /// 获取调度器引用
    pub fn scheduler(&self) -> Arc<TaskScheduler> {
        self.scheduler.clone()
    }

    /// 获取挖矿器引用
    pub fn miner(&self) -> Arc<RwLock<Miner>> {
        self.miner.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_service_creation() {
        let config = ServiceConfig::default();
        let service = FactorizationService::new(config);
        // 验证服务组件创建成功
        assert!(service.cache().should_cache(std::time::Duration::from_millis(100)));
    }
}