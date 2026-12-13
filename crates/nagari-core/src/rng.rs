//! 코어 전용 결정적 난수.
//!
//! 난수는 항상 이 모듈을 통해서만 만들고, 프런트엔드나 셸에서는 생성하지 않는다.

use rand::rand_core::{Infallible, Rng, TryRng};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use serde::{Deserialize, Serialize};

/// 백분율 판정 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiceRoll {
    /// 1~100 사이의 주사위 눈.
    pub roll: u32,
    /// 0~100으로 보정된 성공 확률.
    pub chance: u32,
    /// 성공 여부.
    pub success: bool,
}

/// 세이브에 저장하는 난수기 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RngState {
    pub seed: u64,
    /// 시드 초기화 이후 소비한 32비트 워드 수.
    pub words: u64,
}

/// 소비한 32비트 워드 수를 세는 `StdRng` 래퍼.
#[derive(Debug)]
struct CountingRng {
    inner: StdRng,
    words: u64,
}

impl TryRng for CountingRng {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        self.words += 1;
        self.inner.try_next_u32()
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        self.words += 2;
        self.inner.try_next_u64()
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        self.words += dst.len().div_ceil(4) as u64;
        self.inner.try_fill_bytes(dst)
    }
}

/// 시드로 초기화되는 코어 난수기.
#[derive(Debug)]
pub struct CoreRng {
    seed: u64,
    inner: CountingRng,
}

impl CoreRng {
    pub fn from_seed(seed: u64) -> Self {
        Self {
            seed,
            inner: CountingRng {
                inner: StdRng::seed_from_u64(seed),
                words: 0,
            },
        }
    }

    /// 저장해 둔 시드와 소비 워드 수로 난수기를 복원한다.
    pub fn from_state(state: RngState) -> Self {
        let mut rng = Self::from_seed(state.seed);
        for _ in 0..(state.words / 2) {
            let _ = rng.inner.next_u64();
        }
        if state.words % 2 == 1 {
            let _ = rng.inner.next_u32();
        }
        rng
    }

    /// 현재 시드와 소비 워드 수를 돌려준다.
    #[must_use]
    pub fn state(&self) -> RngState {
        RngState {
            seed: self.seed,
            words: self.inner.words,
        }
    }

    /// 0 이상 `upper` 미만의 정수.
    pub fn roll_below(&mut self, upper: u32) -> u32 {
        debug_assert!(upper > 0, "upper must be positive");
        self.inner.random_range(0..upper)
    }

    /// `min..=max` 범위의 정수.
    pub fn roll_range(&mut self, min: i32, max: i32) -> i32 {
        debug_assert!(min <= max, "min must not exceed max");
        self.inner.random_range(min..=max)
    }

    /// 성공 확률(%)을 0~100으로 자른 뒤 1~100 주사위로 판정한다.
    ///
    /// 확률이 0이면 항상 실패, 100이면 항상 성공한다.
    pub fn roll_percent(&mut self, chance: i32) -> DiceRoll {
        let chance = chance.clamp(0, 100) as u32;
        let roll = self.roll_below(100) + 1;
        DiceRoll {
            roll,
            chance,
            success: roll <= chance,
        }
    }

    /// 가중치 표에서 하나를 골라 인덱스를 돌려준다. 가중치 합은 1 이상이어야 한다.
    pub fn pick_weighted(&mut self, weights: &[u32]) -> usize {
        let total: u32 = weights.iter().sum();
        debug_assert!(total > 0, "weights must not be empty");
        let mut pick = self.roll_below(total);
        for (index, weight) in weights.iter().enumerate() {
            if pick < *weight {
                return index;
            }
            pick -= *weight;
        }
        weights.len().saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_yields_same_sequence() {
        let mut a = CoreRng::from_seed(42);
        let mut b = CoreRng::from_seed(42);
        for _ in 0..32 {
            assert_eq!(a.roll_percent(55), b.roll_percent(55));
        }
    }

    #[test]
    fn probability_is_clamped_between_zero_and_hundred() {
        let mut rng = CoreRng::from_seed(7);
        for _ in 0..200 {
            let never = rng.roll_percent(-25);
            assert!(!never.success);
            assert_eq!(never.chance, 0);

            let always = rng.roll_percent(250);
            assert!(always.success);
            assert_eq!(always.chance, 100);
        }
    }

    #[test]
    fn zero_and_hundred_percent_are_absolute() {
        let mut rng = CoreRng::from_seed(11);
        assert!(!rng.roll_percent(0).success);
        assert!(rng.roll_percent(100).success);
    }

    #[test]
    fn weighted_pick_stays_within_table() {
        let mut rng = CoreRng::from_seed(3);
        let table = [10, 1];
        for _ in 0..64 {
            assert!(rng.pick_weighted(&table) < table.len());
        }
    }

    #[test]
    fn matches_raw_stdrng_sequence() {
        let mut core = CoreRng::from_seed(99);
        let mut raw = StdRng::seed_from_u64(99);
        for _ in 0..50 {
            assert_eq!(core.roll_below(100), raw.random_range(0..100));
            assert_eq!(core.roll_range(-2, 2), raw.random_range(-2..=2));
        }
    }

    #[test]
    fn restore_continues_exact_sequence_across_calls() {
        let mut orig = CoreRng::from_seed(12345);
        for i in 0..25 {
            let _ = orig.roll_percent(40 + (i % 50));
            let _ = orig.pick_weighted(&[54, 26, 14, 6]);
            let _ = orig.roll_range(-2, 2);
        }
        // 홀수 워드 소비가 포함되도록 32비트 워드 1개 소비도 확인한다.
        let _ = orig.inner.next_u32();
        let saved = orig.state();
        assert!(saved.words > 0);

        let mut restored = CoreRng::from_state(saved);
        assert_eq!(restored.state(), saved);
        for _ in 0..100 {
            assert_eq!(orig.roll_percent(50), restored.roll_percent(50));
            assert_eq!(
                orig.pick_weighted(&[62, 24, 10, 4]),
                restored.pick_weighted(&[62, 24, 10, 4])
            );
            assert_eq!(orig.roll_range(-2, 2), restored.roll_range(-2, 2));
        }
        assert_eq!(orig.state(), restored.state());
    }
}
