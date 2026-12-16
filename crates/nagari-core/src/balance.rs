//! 난이도 조정 수치. `content/balance.json`에서 읽는다.

use serde::{Deserialize, Serialize};

/// 쾌적 목표 계산에 쓰는 수치.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComfortBalance {
    /// 지붕 있는 장소의 쾌적 목표.
    pub sheltered_target: i32,
    /// 노출 장소에서 옷 없이 쾌적하다고 느끼는 기준 기온(°C).
    pub exposed_base_ambient_c: i32,
    /// 기준 기온 1도당 쾌적 목표가 움직이는 양.
    pub exposed_per_degree: i32,
    /// 비·눈이 오는데 외투가 없을 때의 추가 추위.
    pub rain_without_coat_penalty: i32,
}

/// 몸 상태 불이익 수치.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionBalance {
    /// 성공 확률 보정 합계의 최대 감소 폭.
    pub max_penalty: i32,
    /// 스트레스 주의 구간 성공 확률 감소.
    pub stress_penalty: i32,
    /// 스트레스 위험 구간 성공 확률 감소.
    pub stress_heavy_penalty: i32,
    /// 고통 주의 구간 성공 확률 감소.
    pub pain_penalty: i32,
    /// 고통 위험 구간 성공 확률 감소.
    pub pain_heavy_penalty: i32,
    /// 체온 주의 구간 성공 확률 감소.
    pub temperature_penalty: i32,
    /// 체온 위험 구간 성공 확률 감소.
    pub temperature_heavy_penalty: i32,
    /// 체온 위험 구간이 이어질 때 체력이 줄어드는 주기(분).
    pub temperature_damage_minutes: u32,
    /// 스트레스 위험 구간에서 잠드는 시간이 늘어나는 양(분).
    pub stress_sleep_latency_minutes: u32,
    /// 체온이 쾌적 목표 쪽으로 1 움직이는 주기(분).
    pub temperature_tick_minutes: u32,
    pub comfort: ComfortBalance,
}

/// 성장 수치.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrowthBalance {
    /// 기술 상한.
    pub skill_cap: i32,
    /// 근육량 1을 올리는 데 필요한 기본 경험치.
    pub muscle_base_xp: i32,
    /// 근육량이 이 값만큼 오를 때마다 필요한 경험치가 1씩 는다.
    pub muscle_levels_per_step: i32,
    /// 기술 1을 올리는 데 필요한 기본 경험치.
    pub skill_base_xp: i32,
    /// 기술이 이 값만큼 오를 때마다 필요한 경험치가 1씩 는다.
    pub skill_levels_per_step: i32,
}

/// 같은 음식을 연달아 먹을 때의 식단 불이익 수치.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DietBalance {
    /// 같은 음식을 한 번 더 연달아 먹을 때마다 줄어드는 허기 회복 비율(%).
    pub satiety_drop_percent: i32,
    /// 연달아 먹더라도 유지되는 최소 허기 회복 비율(%).
    pub min_satiety_percent: i32,
    /// 같은 음식을 한 번 더 연달아 먹을 때마다 더해지는 스트레스.
    pub stress_per_repeat: i32,
    /// 식단 불이익으로 한 끼에 더해지는 최대 스트레스.
    pub max_stress_penalty: i32,
}

impl Default for DietBalance {
    fn default() -> Self {
        Self {
            satiety_drop_percent: 25,
            min_satiety_percent: 25,
            stress_per_repeat: 3,
            max_stress_penalty: 9,
        }
    }
}

/// 콘텐츠에 실린 난이도 조정 수치.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    pub condition: ConditionBalance,
    pub growth: GrowthBalance,
    #[serde(default)]
    pub diet: DietBalance,
}

impl Default for Balance {
    fn default() -> Self {
        Self {
            condition: ConditionBalance {
                max_penalty: 40,
                stress_penalty: 5,
                stress_heavy_penalty: 10,
                pain_penalty: 5,
                pain_heavy_penalty: 10,
                temperature_penalty: 5,
                temperature_heavy_penalty: 10,
                temperature_damage_minutes: 60,
                stress_sleep_latency_minutes: 20,
                temperature_tick_minutes: 10,
                comfort: ComfortBalance {
                    sheltered_target: 50,
                    exposed_base_ambient_c: 18,
                    exposed_per_degree: 3,
                    rain_without_coat_penalty: 8,
                },
            },
            growth: GrowthBalance {
                skill_cap: 20,
                muscle_base_xp: 3,
                muscle_levels_per_step: 5,
                skill_base_xp: 3,
                skill_levels_per_step: 5,
            },
            diet: DietBalance::default(),
        }
    }
}

impl Balance {
    /// 수치가 의미 있는 범위인지 검사한다.
    pub fn validate(&self) -> Result<(), String> {
        let c = &self.condition;
        for (name, value) in [
            ("max_penalty", c.max_penalty),
            ("stress_penalty", c.stress_penalty),
            ("stress_heavy_penalty", c.stress_heavy_penalty),
            ("pain_penalty", c.pain_penalty),
            ("pain_heavy_penalty", c.pain_heavy_penalty),
            ("temperature_penalty", c.temperature_penalty),
            ("temperature_heavy_penalty", c.temperature_heavy_penalty),
            (
                "rain_without_coat_penalty",
                c.comfort.rain_without_coat_penalty,
            ),
        ] {
            if value < 0 {
                return Err(format!("{name}이(가) 음수다: {value}"));
            }
        }
        if c.temperature_damage_minutes < 1 {
            return Err(format!(
                "temperature_damage_minutes가 1 미만이다: {}",
                c.temperature_damage_minutes
            ));
        }
        if c.temperature_tick_minutes < 1 {
            return Err(format!(
                "temperature_tick_minutes가 1 미만이다: {}",
                c.temperature_tick_minutes
            ));
        }
        if !(0..=100).contains(&c.comfort.sheltered_target) {
            return Err(format!(
                "sheltered_target이 0~100 범위를 벗어났다: {}",
                c.comfort.sheltered_target
            ));
        }
        if c.comfort.exposed_per_degree < 1 {
            return Err(format!(
                "exposed_per_degree가 1 미만이다: {}",
                c.comfort.exposed_per_degree
            ));
        }
        let g = &self.growth;
        if !(1..=100).contains(&g.skill_cap) {
            return Err(format!(
                "skill_cap이 1~100 범위를 벗어났다: {}",
                g.skill_cap
            ));
        }
        for (name, value) in [
            ("muscle_base_xp", g.muscle_base_xp),
            ("muscle_levels_per_step", g.muscle_levels_per_step),
            ("skill_base_xp", g.skill_base_xp),
            ("skill_levels_per_step", g.skill_levels_per_step),
        ] {
            if value < 1 {
                return Err(format!("{name}이(가) 1 미만이다: {value}"));
            }
        }
        let d = &self.diet;
        if !(0..=100).contains(&d.satiety_drop_percent) {
            return Err(format!(
                "satiety_drop_percent가 0~100 범위를 벗어났다: {}",
                d.satiety_drop_percent
            ));
        }
        if !(0..=100).contains(&d.min_satiety_percent) {
            return Err(format!(
                "min_satiety_percent가 0~100 범위를 벗어났다: {}",
                d.min_satiety_percent
            ));
        }
        if d.stress_per_repeat < 0 {
            return Err(format!(
                "stress_per_repeat가 음수다: {}",
                d.stress_per_repeat
            ));
        }
        if d.max_stress_penalty < 0 {
            return Err(format!(
                "max_stress_penalty가 음수다: {}",
                d.max_stress_penalty
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_balance_is_valid() {
        assert_eq!(Balance::default().validate(), Ok(()));
    }

    #[test]
    fn rejects_nonsense_numbers() {
        let mut balance = Balance::default();
        balance.condition.temperature_tick_minutes = 0;
        assert!(balance.validate().is_err());

        let mut balance = Balance::default();
        balance.growth.skill_cap = 0;
        assert!(balance.validate().is_err());

        let mut balance = Balance::default();
        balance.condition.comfort.exposed_per_degree = 0;
        assert!(balance.validate().is_err());

        let mut balance = Balance::default();
        balance.diet.satiety_drop_percent = 101;
        assert!(balance.validate().is_err());

        let mut balance = Balance::default();
        balance.diet.stress_per_repeat = -1;
        assert!(balance.validate().is_err());
    }
}
