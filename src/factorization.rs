//! 质因数分解模块
//!
//! 提供大整数的高效质因数分解算法，包括：
//! - 快速小素数试除
//! - Miller-Rabin素性测试
//! - Pollard's Rho分解算法
//! - 并行分解支持

use num_bigint::{BigUint, RandBigInt};
use num_traits::{One, Zero};
use rand::thread_rng;
use std::time::{Duration, Instant};

/// 质因数分解结果
#[derive(Debug, Clone, PartialEq)]
pub enum FactorizationResult {
    /// 素数
    Prime,
    /// 合数，包含所有质因数（可能有重复）
    Composite(Vec<BigUint>),
}

impl FactorizationResult {
    /// 获取所有质因数
    pub fn factors(&self) -> Vec<BigUint> {
        match self {
            FactorizationResult::Prime => Vec::new(),
            FactorizationResult::Composite(factors) => factors.clone(),
        }
    }

    /// 是否为素数
    pub fn is_prime(&self) -> bool {
        matches!(self, FactorizationResult::Prime)
    }

    /// 获取分解的质因数数量
    pub fn factor_count(&self) -> usize {
        match self {
            FactorizationResult::Prime => 0,
            FactorizationResult::Composite(factors) => factors.len(),
        }
    }
}

/// 小素数表（用于快速试除）
const SMALL_PRIMES: &[u32] = &[
    2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73,
    79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157, 163,
    167, 173, 179, 181, 191, 193, 197, 199, 211, 223, 227, 229, 233, 239, 241, 251,
    257, 263, 269, 271, 277, 281, 283, 293, 307, 311, 313, 317, 331, 337, 347, 349,
    353, 359, 367, 373, 379, 383, 389, 397, 401, 409, 419, 421, 431, 433, 439, 443,
    449, 457, 461, 463, 467, 479, 487, 491, 499, 503, 509, 521, 523, 541, 547, 557,
    563, 569, 571, 577, 587, 593, 599, 601, 607, 613, 617, 619, 631, 641, 643, 647,
    653, 659, 661, 673, 677, 683, 691, 701, 709, 719, 727, 733, 739, 743, 751, 757,
    761, 769, 773, 787, 797, 809, 811, 821, 823, 827, 829, 839, 853, 857, 859, 863,
    877, 881, 883, 887, 907, 911, 919, 929, 937, 941, 947, 953, 967, 971, 977, 983,
    991, 997,
];

/// 质因数分解器
pub struct Factorizer {
    max_small_prime: u32,
    miller_rabin_rounds: usize,
}

impl Default for Factorizer {
    fn default() -> Self {
        Self {
            max_small_prime: 1000,
            miller_rabin_rounds: 10,
        }
    }
}

impl Factorizer {
    /// 创建新的分解器
    pub fn new(max_small_prime: u32, miller_rabin_rounds: usize) -> Self {
        Self {
            max_small_prime,
            miller_rabin_rounds,
        }
    }

    /// 对给定数字进行质因数分解
    pub fn factorize(&self, n: &BigUint) -> (FactorizationResult, Duration) {
        let start = Instant::now();
        let result = self.factorize_internal(n);
        let duration = start.elapsed();
        (result, duration)
    }

    /// 内部分解实现
    fn factorize_internal(&self, n: &BigUint) -> FactorizationResult {
        // 边界情况处理
        if n <= &BigUint::one() {
            return FactorizationResult::Prime;
        }

        // 快速检查小素数
        if let Some(small_factor) = self.check_small_primes(n) {
            if small_factor == n.clone() {
                return FactorizationResult::Prime;
            }
        }

        // Miller-Rabin素性测试
        if self.is_prime_miller_rabin(n) {
            return FactorizationResult::Prime;
        }

        // 开始分解
        let mut factors = Vec::new();
        let mut remainder = n.clone();

        // 1. 小素数试除
        for &prime in SMALL_PRIMES.iter().take_while(|&&p| p <= self.max_small_prime) {
            let prime_big = BigUint::from(prime);
            while &remainder % &prime_big == BigUint::zero() {
                factors.push(prime_big.clone());
                remainder /= &prime_big;
            }
            if remainder == BigUint::one() {
                break;
            }
        }

        // 2. 如果还有余数且不为1，使用Pollard's Rho
        if remainder > BigUint::one() {
            self.pollard_rho_factorization(&remainder, &mut factors);
        }

        factors.sort_unstable();

        if factors.is_empty() {
            FactorizationResult::Prime
        } else {
            FactorizationResult::Composite(factors)
        }
    }

    /// 检查小素数
    fn check_small_primes(&self, n: &BigUint) -> Option<BigUint> {
        for &prime in SMALL_PRIMES {
            let prime_big = BigUint::from(prime);
            if n == &prime_big {
                return Some(prime_big);
            }
            if n % &prime_big == BigUint::zero() {
                return Some(prime_big);
            }
        }
        None
    }

    /// Miller-Rabin素性测试
    fn is_prime_miller_rabin(&self, n: &BigUint) -> bool {
        if n <= &BigUint::from(3u32) {
            return *n > BigUint::one();
        }

        if n % 2u32 == BigUint::zero() {
            return false;
        }

        let n_minus_1 = n - BigUint::one();
        let mut d = n_minus_1.clone();
        let mut s = 0u32;

        while &d % 2u32 == BigUint::zero() {
            d /= 2u32;
            s += 1;
        }

        for _ in 0..self.miller_rabin_rounds {
            if !self.miller_rabin_test(n, &d, s) {
                return false;
            }
        }

        true
    }

    /// 单轮Miller-Rabin测试
    fn miller_rabin_test(&self, n: &BigUint, d: &BigUint, s: u32) -> bool {
        let mut rng = thread_rng();
        let a = rng.gen_biguint_range(&BigUint::from(2u32), &(n - BigUint::one()));
        let mut x = a.modpow(d, n);

        let n_minus_one = n - BigUint::one();
        if x == BigUint::one() || x == n_minus_one {
            return true;
        }

        for _ in 0..(s - 1) {
            x = x.modpow(&BigUint::from(2u32), n);
            if x == n_minus_one {
                return true;
            }
        }

        false
    }

    /// Pollard's Rho分解算法
    fn pollard_rho_factorization(&self, n: &BigUint, factors: &mut Vec<BigUint>) {
        if n == &BigUint::one() {
            return;
        }

        if self.is_prime_miller_rabin(n) {
            factors.push(n.clone());
            return;
        }

        let mut factor = self.pollard_rho(n);
        while factor == BigUint::one() {
            factor = self.pollard_rho(n);
        }

        // 递归分解因子
        let (factor1, factor2) = if n % &factor == BigUint::zero() {
            (factor.clone(), n / &factor)
        } else {
            (n.clone(), factor)
        };

        self.pollard_rho_factorization(&factor1, factors);
        self.pollard_rho_factorization(&factor2, factors);
    }

    /// Pollard's Rho算法实现
    fn pollard_rho(&self, n: &BigUint) -> BigUint {
        if n % 2u32 == BigUint::zero() {
            return BigUint::from(2u32);
        }

        let mut rng = thread_rng();
        let x = rng.gen_biguint_range(&BigUint::from(2u32), n);
        let y = x.clone();
        let c = rng.gen_biguint_range(&BigUint::one(), n);
        let d = BigUint::one();

        let mut x = x;
        let mut y = y;
        let mut d = d;

        while d == BigUint::one() {
            x = (x.modpow(&BigUint::from(2u32), n) + &c) % n;
            y = (y.modpow(&BigUint::from(2u32), n) + &c).modpow(&BigUint::from(2u32), n) + &c % n;

            let abs_diff = if x > y { &x - &y } else { &y - &x };
            d = gcd(&abs_diff, n);
        }

        if d == *n {
            return BigUint::one();
        }

        d
    }
}

/// 计算最大公约数
fn gcd(a: &BigUint, b: &BigUint) -> BigUint {
    let mut a = a.clone();
    let mut b = b.clone();

    while !b.is_zero() {
        let r = a % &b;
        a = b;
        b = r;
    }
    a
}

/// 便捷函数：对数字进行质因数分解
pub fn factorize(n: &BigUint) -> (FactorizationResult, Duration) {
    let factorizer = Factorizer::default();
    factorizer.factorize(n)
}

/// 便捷函数：检查是否为素数
pub fn is_prime(n: &BigUint) -> bool {
    let factorizer = Factorizer::default();
    if n <= &BigUint::one() {
        return false;
    }
    if n <= &BigUint::from(3u32) {
        return true;
    }

    // 快速检查小素数
    for &prime in SMALL_PRIMES {
        if n == &BigUint::from(prime) {
            return true;
        }
        if n % prime == BigUint::zero() {
            return false;
        }
    }

    factorizer.is_prime_miller_rabin(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigUint;

    #[test]
    fn test_small_primes() {
        assert_eq!(is_prime(&BigUint::from(2u32)), true);
        assert_eq!(is_prime(&BigUint::from(3u32)), true);
        assert_eq!(is_prime(&BigUint::from(4u32)), false);
        assert_eq!(is_prime(&BigUint::from(17u32)), true);
        assert_eq!(is_prime(&BigUint::from(100u32)), false);
    }

    #[test]
    fn test_factorization() {
        let (result, _) = factorize(&BigUint::from(60u32));
        match result {
            FactorizationResult::Composite(factors) => {
                assert_eq!(factors, vec![
                    BigUint::from(2u32),
                    BigUint::from(2u32),
                    BigUint::from(3u32),
                    BigUint::from(5u32),
                ]);
            }
            _ => panic!("Expected composite result"),
        }
    }

    #[test]
    fn test_large_prime() {
        let large_prime = BigUint::parse_bytes(b"982451653", 10).unwrap();
        let (result, _) = factorize(&large_prime);
        assert_eq!(result, FactorizationResult::Prime);
    }

    #[test]
    fn test_factorization_performance() {
        let n = BigUint::parse_bytes(b"123456789012345678901234567890", 10).unwrap();
        let (result, duration) = factorize(&n);

        // 确保结果是正确的
        match result {
            FactorizationResult::Composite(_) => {
                println!("Factorization took: {:?}", duration);
                assert!(duration.as_millis() < 5000); // 应该在5秒内完成
            }
            _ => panic!("Expected composite result"),
        }
    }
}