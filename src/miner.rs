//! 挖矿系统（预计算系统）
//!
//! 实现智能的质因数分解预计算：
//! - 基于历史请求模式的任务生成
//! - 智能任务选择策略
//! - 随机大数生成
//! - 数学序列生成

use crate::cache::Cache;
use crate::config::MiningConfig;
use crate::factorization::{factorize, FactorizationResult};
use num_bigint::{BigUint, RandBigInt};
use num_traits::{One, Zero, ToPrimitive};
use rand::{thread_rng, Rng};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::time::{interval, timeout};

/// 挖矿器
pub struct Miner {
    /// 挖矿任务队列
    task_sender: mpsc::UnboundedSender<MiningTask>,
    /// 缓存引用
    cache: Arc<dyn Cache>,
    /// 挖矿统计
    stats: Arc<MiningStats>,
    /// 配置
    config: MiningConfig,
    /// 运行状态
    is_running: Arc<tokio::sync::RwLock<bool>>,
}

/// 挖矿任务
#[derive(Debug, Clone)]
pub struct MiningTask {
    /// 目标数字
    pub number: BigUint,
    /// 任务类型
    pub task_type: TaskType,
    /// 优先级
    pub priority: u8,
    /// 创建时间
    pub created_at: Instant,
}

/// 任务类型
#[derive(Debug, Clone)]
pub enum TaskType {
    /// 历史热点附近
    HistoricalHotspot { base: BigUint, offset: i64 },
    /// 随机大数
    Random { digits: usize },
    /// 数学序列
    MathematicalSequence { sequence_type: SequenceType, index: u64 },
    /// 费马数
    FermatNumber { n: u32 },
    /// 梅森数
    MersenneNumber { p: u32 },
}

/// 数学序列类型
#[derive(Debug, Clone)]
pub enum SequenceType {
    /// 费马数序列
    Fermat,
    /// 梅森数序列
    Mersenne,
    /// 卡迈克尔数序列
    Carmichael,
    /// 阶乘数序列
    Factorial,
}

/// 挖矿统计
#[derive(Debug, Default)]
pub struct MiningStats {
    /// 完成的任务数
    pub completed_tasks: std::sync::atomic::AtomicU64,
    /// 成功缓存的任务数
    pub cached_tasks: std::sync::atomic::AtomicU64,
    /// 总计算时间
    pub total_duration: std::sync::atomic::AtomicU64, // 毫秒
    /// 平均任务时长
    pub avg_task_duration: std::sync::atomic::AtomicU64, // 毫秒
    /// 当前队列大小
    pub queue_size: std::sync::atomic::AtomicU64,
}

impl Miner {
    /// 创建新的挖矿器
    pub fn new(cache: Arc<dyn Cache>, config: MiningConfig) -> Self {
        let (task_sender, task_receiver) = mpsc::unbounded_channel();

        let stats = Arc::new(MiningStats::default());
        let is_running = Arc::new(tokio::sync::RwLock::new(false));

        let miner = Self {
            task_sender,
            cache: cache.clone(),
            stats: stats.clone(),
            config,
            is_running: is_running.clone(),
        };

        // 启动挖矿工作线程
        miner.start_mining_workers(task_receiver, cache, stats, is_running);

        miner
    }

    /// 启动挖矿工作线程
    fn start_mining_workers(
        &self,
        mut task_receiver: mpsc::UnboundedReceiver<MiningTask>,
        cache: Arc<dyn Cache>,
        stats: Arc<MiningStats>,
        is_running: Arc<tokio::sync::RwLock<bool>>,
    ) {
        let config = self.config.clone();

        tokio::spawn(async move {
            tracing::info!("Mining workers started");

            while let Some(task) = task_receiver.recv().await {
                // 检查是否应该继续运行
                let running = *is_running.read().await;
                if !running {
                    break;
                }

                // 更新队列大小
                stats.queue_size.store(task_receiver.len() as u64, std::sync::atomic::Ordering::Relaxed);

                // 处理任务
                let completed = Self::process_mining_task(&task, &cache, &config).await;

                // 更新统计信息
                stats.completed_tasks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if completed {
                    stats.cached_tasks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }

            tracing::info!("Mining workers stopped");
        });
    }

    /// 处理单个挖矿任务
    async fn process_mining_task(
        task: &MiningTask,
        cache: &Arc<dyn Cache>,
        config: &MiningConfig,
    ) -> bool {
        let start = Instant::now();

        // 设置超时
        let timeout_duration = Duration::from_secs(config.task_timeout_sec);

        let result = timeout(timeout_duration, async {
            factorize(&task.number)
        })
        .await;

        match result {
            Ok((factorization_result, duration)) => {
                let total_duration = start.elapsed();

                // 如果分解成本足够高，缓存结果
                if cache.should_cache(duration) {
                    match factorization_result {
                        FactorizationResult::Composite(factors) => {
                            cache.insert(task.number.clone(), factors, duration);
                            tracing::debug!(
                                "Cached mining task result for {} in {:?}",
                                task.number,
                                total_duration
                            );
                            return true;
                        }
                        FactorizationResult::Prime => {
                            // 缓存素数结果也是有价值的
                            cache.insert(
                                task.number.clone(),
                                vec![task.number.clone()],
                                duration,
                            );
                            return true;
                        }
                    }
                }

                tracing::trace!(
                    "Mining task {} completed in {:?} (not cached)",
                    task.number,
                    total_duration
                );
            }
            Err(_) => {
                tracing::warn!("Mining task {} timed out", task.number);
            }
        }

        false
    }

    /// 启动挖矿任务生成器
    pub async fn start_task_generation(self: Arc<Self>) {
        let config = self.config.clone();
        let task_sender = self.task_sender.clone();
        let stats = self.stats.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(config.task_generation_interval_sec));

            loop {
                interval.tick().await;

                // 检查是否应该继续运行
                let running = *self.is_running.read().await;
                if !running {
                    break;
                }

                // 生成新的挖矿任务
                let tasks = Self::generate_mining_tasks(&config);
                let task_count = tasks.len();
                stats.queue_size.fetch_add(task_count as u64, std::sync::atomic::Ordering::Relaxed);

                for task in tasks {
                    if task_sender.send(task).is_err() {
                        tracing::warn!("Failed to send mining task - channel closed");
                        break;
                    }
                }

                tracing::debug!("Generated {} mining tasks", task_count);
            }
        });
    }

    /// 生成挖矿任务
    fn generate_mining_tasks(config: &MiningConfig) -> Vec<MiningTask> {
        let mut tasks = Vec::new();
        let mut rng = thread_rng();

        // 生成不同类型的任务
        for i in 0..config.initial_tasks {
            let task_type = match rng.gen_range(0..5) {
                0 => TaskType::Random {
                    digits: rng.gen_range(config.max_number_digits / 2..=config.max_number_digits),
                },
                1 => TaskType::MathematicalSequence {
                    sequence_type: SequenceType::Fermat,
                    index: i as u64,
                },
                2 => TaskType::MathematicalSequence {
                    sequence_type: SequenceType::Mersenne,
                    index: i as u64,
                },
                3 => TaskType::FermatNumber { n: (i % 10) as u32 },
                4 => TaskType::MersenneNumber { p: (i % 31 + 2) as u32 },
                _ => TaskType::Random {
                    digits: config.max_number_digits,
                },
            };

            let number = Self::generate_number_for_task(&task_type, config);

            let task = MiningTask {
                number,
                task_type,
                priority: rng.gen_range(1..=5),
                created_at: Instant::now(),
            };

            tasks.push(task);
        }

        tasks
    }

    /// 为任务类型生成数字
    fn generate_number_for_task(task_type: &TaskType, config: &MiningConfig) -> BigUint {
        match task_type {
            TaskType::Random { digits } => {
                let mut rng = thread_rng();
                rng.gen_biguint((*digits).try_into().unwrap_or(u64::MAX))
            }
            TaskType::MathematicalSequence {
                sequence_type: SequenceType::Fermat,
                index,
            } => {
                // 费马数: 2^(2^n) + 1
                let exponent = BigUint::from(2u32).pow((*index).try_into().unwrap());
                BigUint::from(2u32).pow(exponent.to_u32().unwrap()) + BigUint::one()
            }
            TaskType::MathematicalSequence {
                sequence_type: SequenceType::Mersenne,
                index,
            } => {
                // 梅森数: 2^p - 1
                let p = if *index == 0 { 2 } else { *index as u32 };
                BigUint::from(2u32).pow(p) - BigUint::one()
            }
            TaskType::MathematicalSequence {
                sequence_type: SequenceType::Carmichael,
                index,
            } => {
                // 生成可能的卡迈克尔数
                Self::generate_possible_carmichael_number(*index)
            }
            TaskType::MathematicalSequence {
                sequence_type: SequenceType::Factorial,
                index,
            } => {
                // 生成阶乘数的因数
                Self::generate_factorial_composite(*index)
            }
            TaskType::FermatNumber { n } => {
                let exponent = BigUint::from(2u32).pow(*n);
                BigUint::from(2u32).pow(exponent.to_u32().unwrap()) + BigUint::one()
            }
            TaskType::MersenneNumber { p } => BigUint::from(2u32).pow(*p) - BigUint::one(),
            TaskType::HistoricalHotspot { base, offset } => {
                if *offset >= 0 {
                    base + BigUint::from(*offset as u32)
                } else {
                    let offset_abs = (-*offset) as u32;
                    if base > &BigUint::from(offset_abs) {
                        base - BigUint::from(offset_abs)
                    } else {
                        BigUint::one()
                    }
                }
            }
        }
    }

    /// 生成可能的卡迈克尔数
    fn generate_possible_carmichael_number(index: u64) -> BigUint {
        // 简化实现：生成符合一些条件的奇数
        let start = 561 + index * 1000; // 561是第一个卡迈克尔数
        BigUint::from(start)
    }

    /// 生成阶乘数的因数
    fn generate_factorial_composite(index: u64) -> BigUint {
        if index == 0 {
            return BigUint::from(6u32); // 3! = 6
        }
        if index == 1 {
            return BigUint::from(24u32); // 4! = 24
        }
        if index == 2 {
            return BigUint::from(120u32); // 5! = 120
        }

        // 生成较大的阶乘数的一部分
        let n = (index as u32 + 3).min(20); // 避免阶乘过大
        let mut result = BigUint::one();
        for i in 2..=n {
            result *= BigUint::from(i);
        }
        result
    }

    /// 添加特定的挖矿任务
    pub fn add_task(&self, task: MiningTask) -> Result<(), Box<dyn std::error::Error>> {
        self.task_sender.send(task)?;
        Ok(())
    }

    /// 获取挖矿统计信息
    pub fn get_stats(&self) -> MiningStatsSnapshot {
        let completed = self.stats.completed_tasks.load(std::sync::atomic::Ordering::Relaxed);
        let cached = self.stats.cached_tasks.load(std::sync::atomic::Ordering::Relaxed);
        let total_duration_ms = self.stats.total_duration.load(std::sync::atomic::Ordering::Relaxed);
        let avg_duration_ms = self.stats.avg_task_duration.load(std::sync::atomic::Ordering::Relaxed);
        let queue_size = self.stats.queue_size.load(std::sync::atomic::Ordering::Relaxed);

        MiningStatsSnapshot {
            completed_tasks: completed,
            cached_tasks: cached,
            total_duration: Duration::from_millis(total_duration_ms),
            avg_task_duration: Duration::from_millis(avg_duration_ms),
            queue_size: queue_size as usize,
            cache_hit_rate: if completed > 0 {
                cached as f64 / completed as f64
            } else {
                0.0
            },
        }
    }

    /// 启动挖矿系统
    pub async fn start(self: Arc<Self>) {
        if !self.config.enabled {
            tracing::info!("Mining is disabled in configuration");
            return;
        }

        // 设置运行状态
        *self.is_running.write().await = true;

        tracing::info!("Starting mining system");

        // 启动任务生成
        self.clone().start_task_generation().await;
    }

    /// 停止挖矿系统
    pub async fn stop(&self) {
        *self.is_running.write().await = false;
        tracing::info!("Mining system stopped");
    }
}

/// 挖矿统计快照
#[derive(Debug, Clone)]
pub struct MiningStatsSnapshot {
    /// 完成的任务数
    pub completed_tasks: u64,
    /// 成功缓存的任务数
    pub cached_tasks: u64,
    /// 总计算时间
    pub total_duration: Duration,
    /// 平均任务时长
    pub avg_task_duration: Duration,
    /// 当前队列大小
    pub queue_size: usize,
    /// 缓存命中率
    pub cache_hit_rate: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::{Cache, SimpleCache};

    #[test]
    fn test_task_type_generation() {
        let config = MiningConfig {
            initial_tasks: 10,
            max_number_digits: 50,
            ..Default::default()
        };

        let tasks = Miner::generate_mining_tasks(&config);
        assert_eq!(tasks.len(), 10);

        // 验证所有任务都有有效的数字
        for task in &tasks {
            assert!(task.number > BigUint::zero());
        }
    }

    #[test]
    fn test_number_generation() {
        let config = MiningConfig::default();

        // 测试随机数生成
        let random_task = TaskType::Random { digits: 20 };
        let number = Miner::generate_number_for_task(&random_task, &config);
        assert!(number > BigUint::zero());

        // 测试费马数生成
        let fermat_task = TaskType::FermatNumber { n: 3 };
        let fermat_number = Miner::generate_number_for_task(&fermat_task, &config);
        assert!(fermat_number > BigUint::one());

        // 测试梅森数生成
        let mersenne_task = TaskType::MersenneNumber { p: 5 };
        let mersenne_number = Miner::generate_number_for_task(&mersenne_task, &config);
        assert!(mersenne_number > BigUint::one());
    }

    #[tokio::test]
    async fn test_mining_task_processing() {
        let cache = Arc::new(SimpleCache::new(1)); // 很低的缓存阈值
        let config = MiningConfig {
            task_timeout_sec: 5,
            ..Default::default()
        };

        // 创建一个简单的合成数任务
        let task = MiningTask {
            number: BigUint::from(123456u32),
            task_type: TaskType::Random { digits: 6 },
            priority: 1,
            created_at: Instant::now(),
        };

        let result = Miner::process_mining_task(&task, &cache, &config).await;
        assert!(result || cache.get(&task.number).is_some());
    }

    #[test]
    fn test_mining_stats() {
        let stats = MiningStats::default();
        assert_eq!(stats.completed_tasks.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(stats.cached_tasks.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(stats.queue_size.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    #[test]
    fn test_maths_sequence_generation() {
        // 测试费马数序列
        let fermat_task = TaskType::MathematicalSequence {
            sequence_type: SequenceType::Fermat,
            index: 0,
        };
        let config = MiningConfig::default();
        let number = Miner::generate_number_for_task(&fermat_task, &config);
        assert_eq!(number, BigUint::from(3u32)); // F0 = 2^(2^0) + 1 = 3

        // 测试梅森数序列
        let mersenne_task = TaskType::MathematicalSequence {
            sequence_type: SequenceType::Mersenne,
            index: 0,
        };
        let mersenne_number = Miner::generate_number_for_task(&mersenne_task, &config);
        assert_eq!(mersenne_number, BigUint::from(3u32)); // M2 = 2^2 - 1 = 3
    }
}