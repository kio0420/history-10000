//! 一年的紀錄：事件與帳目。狀態的每一筆人口、財政與領土變動都要能由此對帳。
//!
//! 事件一律用 `key` 指稱勢力、用 `id` 指稱地區，離開模擬後仍有意義。

use alloc::vec::Vec;

use crate::{Fx, state::Polity};

/// 事件分數的各項貢獻，單位與門檻相同；正值推動叛亂，負值抑制。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RebellionFactors {
    pub food_stress: Fx,
    pub tax_burden: Fx,
    pub weak_control: Fx,
    pub identity_gap: Fx,
    pub legitimacy: Fx,
    pub garrison: Fx,
}

impl RebellionFactors {
    pub fn score(&self) -> Fx {
        self.food_stress + self.tax_burden + self.weak_control + self.identity_gap
            - self.legitimacy
            - self.garrison
    }
}

/// 決定一場戰事勝率的條件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleFactors {
    pub win_chance: Fx,
    /// 已計入補給的進攻軍力。
    pub attack_power: i64,
    /// 已計入補給、地形與多線作戰的防守軍力。
    pub defense_power: i64,
    pub attack_supply: Fx,
    pub terrain: Fx,
    /// 守方同時應付的戰線數；無主之地為 1。
    pub fronts: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    RulerChanged {
        polity: u32,
        reign_years: u32,
    },
    FiscalCrisis {
        polity: u32,
        shortfall: i64,
    },
    /// `defender` 為 `NO_POLITY` 時是攻打無主之地。
    Battle {
        attacker: u32,
        defender: u32,
        region: u32,
        /// 攻方是否取得該地。
        taken: bool,
        factors: BattleFactors,
    },
    CapitalMoved {
        polity: u32,
        from: u32,
        to: u32,
    },
    PolityFell {
        polity: u32,
    },
    Rebellion {
        parent: u32,
        polity: u32,
        /// 叛亂分數最高的地區，`factors` 屬於它。
        region: u32,
        regions: u32,
        factors: RebellionFactors,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferReason {
    Conquest,
    Rebellion,
}

/// 一個地區換了控制者。`from`、`to` 是勢力的 `key` 或 `NO_POLITY`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub region: u32,
    pub from: u32,
    pub to: u32,
    pub reason: TransferReason,
}

/// 各項相加等於該地區當年的人口變動。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PopulationChange {
    pub natural: i64,
    pub war: i64,
}

/// 各項相加等於該勢力當年的財政變動。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreasuryChange {
    pub polity: u32,
    pub tax: i64,
    pub upkeep: i64,
    pub court: i64,
    pub campaign: i64,
    /// 付不出來而賴掉的支出。
    pub defaulted: i64,
    /// 滅亡時散失的存量。
    pub lost: i64,
}

impl TreasuryChange {
    pub(crate) fn new(polity: u32) -> Self {
        TreasuryChange {
            polity,
            ..Default::default()
        }
    }

    pub fn total(&self) -> i64 {
        self.tax + self.upkeep + self.court + self.campaign + self.defaulted + self.lost
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct YearRecord {
    pub events: Vec<Event>,
    pub transfers: Vec<Transfer>,
    /// 與 `World::sites` 對應。
    pub population: Vec<PopulationChange>,
    /// 當年存在過的每個勢力各一筆，包含當年滅亡與新成立的。
    pub treasury: Vec<TreasuryChange>,
}

impl YearRecord {
    pub(crate) fn reset(&mut self, regions: usize, polities: &[Polity]) {
        self.events.clear();
        self.transfers.clear();
        self.population.clear();
        self.population.resize(regions, PopulationChange::default());
        self.treasury.clear();
        self.treasury
            .extend(polities.iter().map(|p| TreasuryChange::new(p.key)));
    }
}
