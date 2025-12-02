//! 智能缓存系统
//!
//! 实现分层缓存策略：
//! - L1: 热点数据存储（DashMap哈希表）
//! - L2: 冷数据存储（BTreeMap）
//! - 智能数据迁移和淘汰机制
//! - 基于访问成本的缓存策略

use dashmap::DashMap;
use num_bigint::BigUint;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::time::interval;

use crate::config::CachingConfig;

/// 缓存接口
pub trait Cache: Send + Sync {
    /// 获取缓存值
    fn get(&self, key: &BigUint) -> Option<Vec<BigUint>>;

    /// 插入缓存值
    fn insert(&self, key: BigUint, value: Vec<BigUint>, cost: Duration);

    /// 判断是否应该缓存（基于成本）
    fn should_cache(&self, cost: Duration) -> bool;

    /// 获取缓存统计信息
    fn stats(&self) -> CacheStats;
}

/// 缓存统计信息
#[derive(Debug, Clone)]
pub struct CacheStats {
    /// 热点数据大小
    pub hot_size: usize,
    /// 冷数据大小
    pub cold_size: usize,
    /// 总命中次数
    pub hits: u64,
    /// 总未命中次数
    pub misses: u64,
    /// 缓存命中率
    pub hit_rate: f64,
}

impl Default for CacheStats {
    fn default() -> Self {
        Self {
            hot_size: 0,
            cold_size: 0,
            hits: 0,
            misses: 0,
            hit_rate: 0.0,
        }
    }
}

/// 智能缓存实现
pub struct SmartCache {
    // 热点数据存储（高并发访问）
    hot_data: DashMap<BigUint, Vec<BigUint>>,

    // 冷数据存储（有序结构）
    cold_data: RwLock<BTreeMap<BigUint, Vec<BigUint>>>,

    // 访问计数器
    access_counter: DashMap<BigUint, AtomicUsize>,

    // 缓存成本阈值
    cost_threshold: Duration,

    // 最大热点数据条目数
    max_hot_entries: usize,

    // 统计信息
    hits: AtomicUsize,
    misses: AtomicUsize,

    // 配置
    config: CachingConfig,
}

impl SmartCache {
    /// 创建新的智能缓存
    pub fn new(config: CachingConfig) -> Self {
        Self {
            hot_data: DashMap::new(),
            cold_data: RwLock::new(BTreeMap::new()),
            access_counter: DashMap::new(),
            cost_threshold: Duration::from_millis(config.cost_threshold_ms),
            max_hot_entries: config.max_hot_entries,
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
            config,
        }
    }

    /// 启动缓存维护任务
    pub async fn start_maintenance_task(self: Arc<Self>) {
        let cache = self.clone();
        let promotion_interval = Duration::from_secs(self.config.promotion_interval_sec);

        tokio::spawn(async move {
            let mut interval = interval(promotion_interval);
            loop {
                interval.tick().await;
                cache.promote_cold_data();
                cache.evict_excess_hot_data();
            }
        });
    }

    /// 推广冷数据到热点数据
    fn promote_cold_data(&self) {
        // 1. 收集需要提升的候选项
        let mut candidates = Vec::new();

        // 遍历冷数据，找到高频访问的项
        if let Ok(cold_read) = self.cold_data.read() {
            for (key, _) in cold_read.iter() {
                if let Some(counter) = self.access_counter.get(key) {
                    let count = counter.load(Ordering::Relaxed);
                    if count >= 3 { // 访问3次以上考虑提升
                        candidates.push((key.clone(), count));
                    }
                }
            }
        }

        // 2. 按访问频率排序，提升前N个
        candidates.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let promote_count = (self.max_hot_entries / 10).max(1); // 提升10%的容量

        for (key, _) in candidates.iter().take(promote_count) {
            // 从冷数据移除
            if let Ok(mut cold_write) = self.cold_data.write() {
                if let Some(value) = cold_write.remove(key) {
                    // 加入热点数据
                    self.hot_data.insert(key.clone(), value);
                    tracing::debug!("Promoted {} from cold to hot cache", key);
                }
            }
        }
    }

    /// 淘汰过量的热点数据
    fn evict_excess_hot_data(&self) {
        let current_size = self.hot_data.len();

        if current_size > self.max_hot_entries {
            let excess = current_size - self.max_hot_entries;

            // 收集候选项（访问频率最低的）
            let mut candidates = Vec::new();

            for entry in self.hot_data.iter() {
                let key = entry.key().clone();
                let count = self.access_counter
                    .get(&key)
                    .map(|c| c.load(Ordering::Relaxed))
                    .unwrap_or(0);
                candidates.push((key, count));
            }

            // 按访问频率排序
            candidates.sort_by_key(|(_, count)| *count);

            // 移除访问频率最低的项到冷数据
            for (key, _value) in candidates.iter().take(excess) {
                if let Some((_, hot_value)) = self.hot_data.remove(key) {
                    if let Ok(mut cold_write) = self.cold_data.write() {
                        cold_write.insert(key.clone(), hot_value);
                        tracing::debug!("Demoted {} from hot to cold cache", key);
                    }
                }
            }
        }
    }

    /// 更新访问计数
    fn increment_access_count(&self, key: &BigUint) {
        let counter = self.access_counter
            .entry(key.clone())
            .or_insert_with(|| AtomicUsize::new(0));

        let old_count = counter.fetch_add(1, Ordering::Relaxed);

        // 如果是首次访问，重置计数器
        if old_count == 0 {
            counter.store(1, Ordering::Relaxed);
        }
    }
}

impl Cache for SmartCache {
    fn get(&self, key: &BigUint) -> Option<Vec<BigUint>> {
        // 首先检查热点数据
        if let Some(value) = self.hot_data.get(key) {
            self.increment_access_count(key);
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Some(value.clone());
        }

        // 检查冷数据
        if let Ok(cold_read) = self.cold_data.read() {
            if let Some(value) = cold_read.get(key) {
                self.increment_access_count(key);
                self.hits.fetch_add(1, Ordering::Relaxed);
                return Some(value.clone());
            }
        }

        self.misses.fetch_add(1, Ordering::Relaxed);
        None
    }

    fn insert(&self, key: BigUint, value: Vec<BigUint>, cost: Duration) {
        if !self.should_cache(cost) {
            return;
        }

        // 如果热点数据还有空间，直接插入
        if self.hot_data.len() < self.max_hot_entries {
            let key_clone = key.clone();
            self.hot_data.insert(key_clone.clone(), value);
            self.access_counter.insert(key_clone, AtomicUsize::new(1));
            tracing::debug!("Inserted {} into hot cache", key);
        } else {
            // 否则插入冷数据
            let key_clone = key.clone();
            if let Ok(mut cold_write) = self.cold_data.write() {
                cold_write.insert(key_clone.clone(), value);
                self.access_counter.insert(key_clone, AtomicUsize::new(1));
                tracing::debug!("Inserted {} into cold cache", key);
            }
        }
    }

    fn should_cache(&self, cost: Duration) -> bool {
        cost >= self.cost_threshold
    }

    fn stats(&self) -> CacheStats {
        let hits = self.hits.load(Ordering::Relaxed) as u64;
        let misses = self.misses.load(Ordering::Relaxed) as u64;
        let total = hits + misses;
        let hit_rate = if total > 0 {
            hits as f64 / total as f64
        } else {
            0.0
        };

        CacheStats {
            hot_size: self.hot_data.len(),
            cold_size: self.cold_data.read().map(|r| r.len()).unwrap_or(0),
            hits,
            misses,
            hit_rate,
        }
    }
}

/// 简单缓存实现（用于测试）
pub struct SimpleCache {
    data: DashMap<BigUint, Vec<BigUint>>,
    cost_threshold: Duration,
}

impl SimpleCache {
    pub fn new(cost_threshold_ms: u64) -> Self {
        Self {
            data: DashMap::new(),
            cost_threshold: Duration::from_millis(cost_threshold_ms),
        }
    }
}

impl Cache for SimpleCache {
    fn get(&self, key: &BigUint) -> Option<Vec<BigUint>> {
        self.data.get(key).map(|v| v.clone())
    }

    fn insert(&self, key: BigUint, value: Vec<BigUint>, cost: Duration) {
        if self.should_cache(cost) {
            self.data.insert(key, value);
        }
    }

    fn should_cache(&self, cost: Duration) -> bool {
        cost >= self.cost_threshold
    }

    fn stats(&self) -> CacheStats {
        CacheStats {
            hot_size: self.data.len(),
            cold_size: 0,
            hits: 0,
            misses: 0,
            hit_rate: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_simple_cache() {
        let cache = SimpleCache::new(100);
        let key = BigUint::from(42u32);
        let value = vec![BigUint::from(2u32), BigUint::from(3u32)];

        // 测试should_cache
        assert!(!cache.should_cache(Duration::from_millis(50)));
        assert!(cache.should_cache(Duration::from_millis(150)));

        // 测试插入和获取
        cache.insert(key.clone(), value.clone(), Duration::from_millis(150));
        let retrieved = cache.get(&key);
        assert_eq!(retrieved, Some(value));

        // 测试不存在的键
        let nonexistent = cache.get(&BigUint::from(100u32));
        assert_eq!(nonexistent, None);
    }

    #[tokio::test]
    async fn test_smart_cache() {
        let config = CachingConfig {
            cost_threshold_ms: 100,
            max_hot_entries: 10,
            promotion_interval_sec: 1,
        };
        let cache = Arc::new(SmartCache::new(config));

        let key = BigUint::from(42u32);
        let value = vec![BigUint::from(2u32), BigUint::from(3u32)];

        // 测试插入和获取
        cache.insert(key.clone(), value.clone(), Duration::from_millis(150));
        let retrieved = cache.get(&key);
        assert_eq!(retrieved, Some(value));

        // 测试统计信息
        let stats = cache.stats();
        assert_eq!(stats.hot_size, 1);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 0);

        // 启动维护任务
        let cache_clone = cache.clone();
        tokio::spawn(async move {
            cache_clone.start_maintenance_task().await;
        });

        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}