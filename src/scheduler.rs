//! 动态任务调度器
//!
//! 实现智能线程池管理和负载均衡：
//! - 动态调整搜索和挖矿线程数量
//! - 负载监控和自动重平衡
//! - 并发请求管理

use crate::config::ThreadingConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::time::{interval, Duration};

/// 任务调度器
pub struct TaskScheduler {
    /// 当前搜索线程数
    search_threads: AtomicUsize,
    /// 当前挖矿线程数
    mining_threads: AtomicUsize,
    /// 活跃请求数
    active_requests: AtomicUsize,
    /// 总请求数
    total_requests: AtomicUsize,
    /// 配置
    config: ThreadingConfig,
}

impl TaskScheduler {
    /// 创建新的任务调度器
    pub fn new(config: ThreadingConfig) -> Self {
        let total_cores = config.get_total_cores();
        let initial_search = config.get_initial_search_threads();
        let initial_mining = config.get_initial_mining_threads();

        tracing::info!(
            "Initializing TaskScheduler: {} total cores, {} search threads, {} mining threads",
            total_cores, initial_search, initial_mining
        );

        Self {
            search_threads: AtomicUsize::new(initial_search),
            mining_threads: AtomicUsize::new(initial_mining),
            active_requests: AtomicUsize::new(0),
            total_requests: AtomicUsize::new(0),
            config,
        }
    }

    /// 获取当前搜索线程数
    pub fn get_search_threads(&self) -> usize {
        self.search_threads.load(Ordering::Relaxed)
    }

    /// 获取当前挖矿线程数
    pub fn get_mining_threads(&self) -> usize {
        self.mining_threads.load(Ordering::Relaxed)
    }

    /// 增加活跃请求
    pub fn increment_active_requests(&self) -> usize {
        let active = self.active_requests.fetch_add(1, Ordering::Relaxed);
        let total = self.total_requests.fetch_add(1, Ordering::Relaxed);

        tracing::debug!(
            "Request started: active={}, total={}",
            active + 1,
            total + 1
        );

        active + 1
    }

    /// 减少活跃请求
    pub fn decrement_active_requests(&self) -> usize {
        let active = self.active_requests.fetch_sub(1, Ordering::Relaxed);
        tracing::debug!("Request completed: active={}", active.saturating_sub(1));
        active.saturating_sub(1)
    }

    /// 获取当前活跃请求数
    pub fn get_active_requests(&self) -> usize {
        self.active_requests.load(Ordering::Relaxed)
    }

    /// 获取总请求数
    pub fn get_total_requests(&self) -> usize {
        self.total_requests.load(Ordering::Relaxed)
    }

    /// 动态重平衡线程分配
    pub fn rebalance(&self) {
        let total_cores = self.config.get_total_cores();
        let active = self.active_requests.load(Ordering::Relaxed);

        // 计算搜索线程比例（基于活跃请求数）
        let search_ratio = self.calculate_search_ratio(active, total_cores);
        let search_threads = (total_cores as f64 * search_ratio) as usize;
        let mining_threads = total_cores - search_threads;

        // 确保至少有一个线程用于每个任务类型
        let search_threads = search_threads.max(1).min(total_cores.saturating_sub(1));
        let mining_threads = mining_threads.max(0);

        // 更新线程计数
        self.search_threads.store(search_threads, Ordering::Relaxed);
        self.mining_threads.store(mining_threads, Ordering::Relaxed);

        tracing::info!(
            "Rebalanced threads: {} search, {} mining (active requests: {})",
            search_threads,
            mining_threads,
            active
        );

        // 记录指标
        // metrics::gauge!("scheduler.search_threads", search_threads as f64);
        // metrics::gauge!("scheduler.mining_threads", mining_threads as f64);
        // metrics::gauge!("scheduler.active_requests", active as f64);
    }

    /// 计算搜索线程比例
    fn calculate_search_ratio(&self, active_requests: usize, total_cores: usize) -> f64 {
        // 基础比例：根据请求数量动态调整
        let base_ratio = if active_requests == 0 {
            // 没有请求时，使用初始配置比例
            self.config.initial_search_ratio
        } else {
            // 根据请求数量计算比例
            // 每个活跃请求增加一些搜索线程容量
            let request_ratio = (active_requests as f64) / (total_cores as f64 * 2.0);
            (self.config.initial_search_ratio + request_ratio).min(0.9)
        };

        // 考虑系统负载的调整
        let cpu_factor = if active_requests > total_cores {
            // 高负载时优先保证搜索性能
            0.8
        } else {
            // 中低负载时可以给挖矿更多资源
            0.5
        };

        // 综合计算最终比例
        (base_ratio * 0.7 + cpu_factor * 0.3).max(0.1).min(0.8)
    }

    /// 启动负载监控任务
    pub async fn start_monitoring(self: Arc<Self>) {
        let scheduler = self.clone();
        let interval_sec = self.config.rebalance_interval_sec;

        tracing::info!("Starting load monitoring with {}s interval", interval_sec);

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(interval_sec));

            loop {
                interval.tick().await;
                scheduler.rebalance();
                scheduler.log_system_stats();
            }
        });
    }

    /// 记录系统统计信息
    fn log_system_stats(&self) {
        let active = self.get_active_requests();
        let total = self.get_total_requests();
        let search = self.get_search_threads();
        let mining = self.get_mining_threads();

        tracing::debug!(
            "System stats - Active: {}, Total: {}, Search threads: {}, Mining threads: {}",
            active,
            total,
            search,
            mining
        );

        // 记录Prometheus指标
        // metrics::counter!("scheduler.total_requests").increment(0); // 只创建计数器
        // metrics::gauge!("scheduler.active_requests", active);
        // metrics::gauge!("scheduler.search_threads", search);
        // metrics::gauge!("scheduler.mining_threads", mining);
    }

    /// 检查是否应该接受新请求
    pub fn should_accept_request(&self) -> bool {
        let active = self.get_active_requests();
        let total_cores = self.config.get_total_cores();

        // 如果活跃请求数超过核心数的2倍，开始限流
        let threshold = total_cores * 2;

        if active >= threshold {
            tracing::warn!(
                "Request throttled: active={} > threshold={}",
                active,
                threshold
            );
            false
        } else {
            true
        }
    }

    /// 获取调度器统计信息
    pub fn get_stats(&self) -> SchedulerStats {
        SchedulerStats {
            active_requests: self.get_active_requests(),
            total_requests: self.get_total_requests(),
            search_threads: self.get_search_threads(),
            mining_threads: self.get_mining_threads(),
            total_cores: self.config.get_total_cores(),
            current_search_ratio: self.get_search_threads() as f64 / self.config.get_total_cores() as f64,
        }
    }

    /// 手动设置线程分配（用于测试）
    pub fn set_thread_allocation(&self, search_threads: usize, mining_threads: usize) {
        let total = self.config.get_total_cores();
        if search_threads + mining_threads <= total {
            self.search_threads.store(search_threads, Ordering::Relaxed);
            self.mining_threads.store(mining_threads, Ordering::Relaxed);
            tracing::info!(
                "Manual thread allocation: {} search, {} mining",
                search_threads,
                mining_threads
            );
        } else {
            tracing::warn!(
                "Invalid thread allocation: {}+{} > total cores {}",
                search_threads,
                mining_threads,
                total
            );
        }
    }
}

/// 调度器统计信息
#[derive(Debug, Clone)]
pub struct SchedulerStats {
    /// 当前活跃请求数
    pub active_requests: usize,
    /// 总请求数
    pub total_requests: usize,
    /// 当前搜索线程数
    pub search_threads: usize,
    /// 当前挖矿线程数
    pub mining_threads: usize,
    /// 总核心数
    pub total_cores: usize,
    /// 当前搜索线程比例
    pub current_search_ratio: f64,
}

/// 请求计数器（RAII模式）
pub struct RequestGuard<'a> {
    scheduler: &'a TaskScheduler,
}

impl<'a> RequestGuard<'a> {
    /// 创建新的请求守护
    pub fn new(scheduler: &'a TaskScheduler) -> Self {
        scheduler.increment_active_requests();
        Self { scheduler }
    }
}

impl<'a> Drop for RequestGuard<'a> {
    fn drop(&mut self) {
        self.scheduler.decrement_active_requests();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scheduler_initialization() {
        let config = ThreadingConfig::default();
        let scheduler = TaskScheduler::new(config);

        let total = config.get_total_cores();
        let search = scheduler.get_search_threads();
        let mining = scheduler.get_mining_threads();

        assert_eq!(search + mining, total);
        assert!(search >= 1);
        assert!(mining >= 0);
    }

    #[test]
    fn test_request_tracking() {
        let config = ThreadingConfig::default();
        let scheduler = TaskScheduler::new(config);

        assert_eq!(scheduler.get_active_requests(), 0);
        assert_eq!(scheduler.get_total_requests(), 0);

        {
            let _guard = RequestGuard::new(&scheduler);
            assert_eq!(scheduler.get_active_requests(), 1);
            assert_eq!(scheduler.get_total_requests(), 1);

            {
                let _guard2 = RequestGuard::new(&scheduler);
                assert_eq!(scheduler.get_active_requests(), 2);
                assert_eq!(scheduler.get_total_requests(), 2);
            }

            assert_eq!(scheduler.get_active_requests(), 1);
        }

        assert_eq!(scheduler.get_active_requests(), 0);
    }

    #[test]
    fn test_thread_rebalancing() {
        let config = ThreadingConfig::default();
        let scheduler = TaskScheduler::new(config);

        let initial_search = scheduler.get_search_threads();
        let initial_mining = scheduler.get_mining_threads();

        // 模拟高负载
        for _ in 0..10 {
            scheduler.increment_active_requests();
        }

        scheduler.rebalance();

        let new_search = scheduler.get_search_threads();
        let new_mining = scheduler.get_mining_threads();

        // 高负载时应该增加搜索线程
        assert!(new_search >= initial_search);

        // 清理
        for _ in 0..10 {
            scheduler.decrement_active_requests();
        }
    }

    #[test]
    fn test_request_acceptance() {
        let config = ThreadingConfig {
            total_cores: 4,
            ..Default::default()
        };
        let scheduler = TaskScheduler::new(config);

        assert!(scheduler.should_accept_request());

        // 增加请求直到达到阈值
        let threshold = config.get_total_cores() * 2;
        for _ in 0..threshold {
            scheduler.increment_active_requests();
        }

        assert!(!scheduler.should_accept_request());

        // 减少一个请求
        scheduler.decrement_active_requests();
        assert!(scheduler.should_accept_request());
    }

    #[test]
    fn test_manual_thread_allocation() {
        let config = ThreadingConfig::default();
        let scheduler = TaskScheduler::new(config);

        scheduler.set_thread_allocation(3, 1);
        assert_eq!(scheduler.get_search_threads(), 3);
        assert_eq!(scheduler.get_mining_threads(), 1);

        // 测试无效分配
        let total = config.get_total_cores();
        scheduler.set_thread_allocation(total + 1, 1);
        // 应该保持之前的值
        assert_eq!(scheduler.get_search_threads(), 3);
        assert_eq!(scheduler.get_mining_threads(), 1);
    }

    #[test]
    fn test_search_ratio_calculation() {
        let config = ThreadingConfig {
            total_cores: 8,
            initial_search_ratio: 0.3,
            ..Default::default()
        };
        let scheduler = TaskScheduler::new(config);

        // 无请求时应该使用初始比例
        let ratio0 = scheduler.calculate_search_ratio(0, 8);
        assert!((ratio0 - 0.3).abs() < 0.1);

        // 高负载时应该增加搜索线程
        let ratio_high = scheduler.calculate_search_ratio(16, 8);
        assert!(ratio_high > ratio0);

        // 比例应该在合理范围内
        assert!(ratio_high >= 0.1);
        assert!(ratio_high <= 0.9);
    }
}