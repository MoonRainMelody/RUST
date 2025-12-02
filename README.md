# 质因数分解服务 (Factorization Service)

一个高性能的质因数分解网络服务，使用Rust实现，提供智能缓存、动态负载均衡和预计算功能。

## 功能特性

### 核心功能
- **大整数质因数分解**：支持任意大小整数的质因数分解
- **智能缓存系统**：分层缓存（热点数据 + 冷数据）
- **动态负载均衡**：根据负载自动调整线程分配
- **并发请求处理**：高并发处理能力
- **预计算挖矿系统**：智能预计算常用分解结果

### 算法特性
- **Pollard's Rho算法**：高效的复合数分解
- **Miller-Rabin素性测试**：快速素数检测
- **小素数试除**：快速分解小因子
- **并行计算**：支持多核并行处理

### API功能
- **RESTful API**：标准的HTTP接口
- **多种进制支持**：十进制、十六进制、二进制、八进制
- **健康检查**：服务状态监控
- **统计信息**：详细的运行时统计
- **Prometheus指标**：监控指标导出

## 快速开始

### 环境要求
- Rust 1.70+
- 系统要求：支持多核CPU

### 安装运行

1. **克隆项目**
```bash
git clone <repository-url>
cd homework
```

2. **编译项目**
```bash
cargo build --release
```

3. **运行服务**
```bash
# 使用默认配置
cargo run --bin factorization-service

# 使用配置文件
FACTORIZATION_CONFIG=config.toml cargo run --bin factorization-service

# 设置日志级别
RUST_LOG=debug cargo run --bin factorization-service
```

### Docker部署

```dockerfile
# 构建镜像
docker build -t factorization-service .

# 运行容器
docker run -p 8080:8080 -e RUST_LOG=info factorization-service
```

## API使用

### 基本分解请求

```bash
curl -X POST http://localhost:8080/api/v1/factorize \
  -H "Content-Type: application/json" \
  -d '{"number": "12345678901234567890"}'
```

**响应示例：**
```json
{
  "number": "12345678901234567890",
  "status": "composite",
  "factors": ["2", "3", "3", "5", "7", "13", "37", "43", "271", "727", "1193", "5449", "12481", "735471801"],
  "cached": false,
  "duration_ms": 1250,
  "digits": 20
}
```

### 支持的数字格式

- **十进制**：`"123456789"`
- **十六进制**：`"0x1A2B3C4D"`
- **二进制**：`"0b101010111100"`
- **八进制**：`"0o1234567"`

### 健康检查

```bash
curl http://localhost:8080/health
```

### 统计信息

```bash
curl http://localhost:8080/stats
```

### Prometheus指标

```bash
curl http://localhost:8080/metrics
```

## 配置说明

### 服务器配置
```toml
[server]
host = "0.0.0.0"          # 监听地址
port = 8080                # 监听端口
max_request_size_mb = 10    # 最大请求大小
```

### 缓存配置
```toml
[caching]
cost_threshold_ms = 100     # 缓存阈值（毫秒）
max_hot_entries = 10000     # 热点数据最大条目
promotion_interval_sec = 300 # 数据提升间隔
```

### 线程配置
```toml
[threads]
total_cores = 0            # 总核心数（0=自动检测）
initial_search_ratio = 0.3 # 搜索线程初始比例
rebalance_interval_sec = 5  # 重平衡间隔
```

### 挖矿配置
```toml
[mining]
enabled = true                     # 启用挖矿
initial_tasks = 100                # 初始任务数
task_generation_interval_sec = 10  # 任务生成间隔
max_number_digits = 100            # 最大数字位数
task_timeout_sec = 300             # 任务超时
```

### 环境变量

| 变量名 | 说明 | 默认值 |
|--------|------|--------|
| `FACTORIZATION_CONFIG` | 配置文件路径 | 无 |
| `FACTORIZATION_PORT` | 服务端口 | 8080 |
| `FACTORIZATION_HOST` | 服务地址 | 0.0.0.0 |
| `FACTORIZATION_CACHE_THRESHOLD_MS` | 缓存阈值 | 100 |
| `FACTORIZATION_TOTAL_CORES` | 核心数 | 0（自动检测） |
| `FACTORIZATION_MINING_ENABLED` | 启用挖矿 | true |
| `RUST_LOG` | 日志级别 | info |

## 性能优化

### 缓存策略
- **热点数据**：使用并发哈希表存储高频访问的分解结果
- **冷数据**：使用B树存储低频访问的分解结果
- **智能迁移**：定期将热点冷数据提升到热缓存
- **成本感知**：只有分解成本超过阈值的才会被缓存

### 负载均衡
- **动态线程分配**：根据活跃请求数动态调整搜索和挖矿线程
- **请求限流**：防止过载，保护系统稳定性
- **工作窃取**：优化线程间负载分配

### 算法优化
- **多级筛法**：预计算小素数表
- **并行分解**：对大数使用并行Pollard's Rho
- **快速试除**：小素数快速试除

## 监控和指标

### 关键指标
| 指标 | 描述 | 目标值 |
|------|------|--------|
| 请求延迟 | P99响应时间 | <200ms |
| 缓存命中率 | 热点数据命中率 | >85% |
| 分解吞吐量 | 每秒处理请求数 | >1000 RPS |
| 挖矿效率 | 每小时缓存新增数 | >500 |

### 端点监控
- `/health` - 服务健康状态
- `/stats` - 详细统计信息
- `/metrics` - Prometheus格式指标

## 开发和测试

### 运行测试
```bash
cargo test
```

### 基准测试
```bash
cargo bench
```

### 代码格式化
```bash
cargo fmt
```

### 代码检查
```bash
cargo clippy
```

## 部署架构

### 单机部署
```
Internet
    ↓
[Nginx/HAProxy] (可选)
    ↓
[Factorization Service]
    ↓
[Local Cache]
```

### 分布式部署
```
Internet
    ↓
[Load Balancer]
    ↓
[Service Instance 1]  [Service Instance 2]  [Service Instance N]
    ↓                     ↓                     ↓
[Redis Cluster] ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ← ←
```

## 故障排除

### 常见问题

**Q: 服务启动失败**
A: 检查端口是否被占用，查看日志输出

**Q: 分解速度慢**
A: 检查系统负载，考虑增加CPU核心或调整线程配置

**Q: 内存使用过高**
A: 减少缓存大小或降低缓存阈值

**Q: 缓存命中率低**
A: 调整缓存策略，增加预热任务

### 日志分析
```bash
# 启用详细日志
RUST_LOG=debug cargo run

# 查看特定模块日志
RUST_LOG=factorization_service=debug cargo run
```

## 贡献指南

1. Fork项目
2. 创建功能分支
3. 提交更改
4. 推送到分支
5. 创建Pull Request

## 许可证

本项目采用MIT许可证。详见[LICENSE](LICENSE)文件。

## 更新日志

### v0.1.0
- 初始版本
- 基础质因数分解功能
- 智能缓存系统
- RESTful API
- 监控和指标

---

## 联系方式

如有问题或建议，请通过以下方式联系：
- 提交Issue
- 发送邮件
- 参与讨论

感谢使用质因数分解服务！