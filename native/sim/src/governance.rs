//! S6 deterministic, hypothetical project policy admission/ledger.
//! No legal authority is inferred from a source document or fiscal report.
use crate::{economy, phases, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const SCHEMA: &str = "urbanthat-governance-s6/1";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Branch {
    A,
    B,
    Both,
}
impl Branch {
    fn includes(self, b: usize) -> bool {
        matches!((self, b), (Self::A, 0) | (Self::B, 1) | (Self::Both, 0 | 1))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    District,
    Settlements(Vec<u64>),
    Roads(Vec<u64>),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Housing { units_per_year: u32 },
    Jobs { sector: u8, jobs_per_year: u32 },
    Service { annual_slots_each: u32 },
    CloseRoads,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub branch: Branch,
    pub scope: Scope,
    pub effect: Effect,
    pub priority: u16,
    pub start: u32,
    pub end: Option<u32>,
    pub phase: Option<u64>,
    pub depends_on: Vec<u64>,
    pub setup_capex_rub: u64,
    pub annual_capex_rub: u64,
    pub annual_opex_rub: u64,
    pub authority_assumption: String,
    pub provenance: Provenance,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub schema: u32,
    pub base_year: u32,
    pub years: u32,
    pub annual_limit_rub: u64,
    pub total_limit_rub: u64,
    pub policies: Vec<Policy>,
    pub budget_basis: Provenance,
}
impl Default for Book {
    fn default() -> Self {
        Self{schema:1,base_year:2025,years:10,annual_limit_rub:30_000_000,total_limit_rub:100_000_000,policies:vec![],budget_basis:Provenance{source:"S6 · условный общий сценарный лимит".into(),vintage:"денежные единицы года цен проекта".into(),basis:"Не утверждённый бюджет, не свободные средства, не подтверждённые полномочия. Base и A/B независимы.".into(),conditional:true}}
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    pub settlements: BTreeSet<u64>,
    pub roads: BTreeSet<u64>,
    pub phases: phases::Book,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Disabled,
    OtherBranch,
    Outside,
    ScopeUnavailable,
    Conflict { winner: u64 },
    Dependency { policy: u64 },
    Budget,
    Applied,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub policy: u64,
    pub status: Status,
    pub active_start: Option<u32>,
    pub active_end: Option<u32>,
    pub days: u32,
    pub capex_rub: u64,
    pub opex_rub: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Year {
    pub year: u32,
    pub decisions: Vec<Decision>,
    pub capex_rub: u64,
    pub opex_rub: u64,
    pub annual_balance_rub: u64,
    pub total_balance_rub: u64,
    pub effect: economy::AnnualEffect,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub branches: [Vec<Year>; 2],
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Active {
    pub services: BTreeMap<u64, u32>,
    pub roads: BTreeSet<u64>,
    pub policy_ids: Vec<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Housing,
    Jobs(u8),
    Service(u64),
    Road(u64),
}
fn keys(p: &Policy) -> Vec<Key> {
    match (&p.scope, &p.effect) {
        (Scope::District, Effect::Housing { .. }) => vec![Key::Housing],
        (Scope::District, Effect::Jobs { sector, .. }) => vec![Key::Jobs(*sector)],
        (Scope::Settlements(ids), Effect::Service { .. }) => {
            ids.iter().copied().map(Key::Service).collect()
        }
        (Scope::Roads(ids), Effect::CloseRoads) => ids.iter().copied().map(Key::Road).collect(),
        _ => vec![],
    }
}
fn day_number(d: u32) -> u32 {
    let y = d / 10000;
    let m = d / 100 % 100;
    let day = d % 100;
    let prior = y - 1;
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][(m - 1) as usize];
    prior * 365 + prior / 4 - prior / 100 + prior / 400 + before + u32::from(leap && m > 2) + day
        - 1
}
fn yearly(y: u32) -> u32 {
    y * 10000 + 101
}
fn window(p: &Policy, y: u32) -> Option<(u32, u32)> {
    let start = p.start.max(yearly(y));
    let end = p.end.unwrap_or(yearly(y + 1)).min(yearly(y + 1));
    (start < end).then_some((start, end))
}
fn scope_available(p: &Policy, c: &Context, branch: usize, w: (u32, u32)) -> bool {
    let ids = match &p.scope {
        Scope::District => return true,
        Scope::Settlements(x) | Scope::Roads(x) => x,
    };
    ids.iter().all(|id| {
        let Some(x) = c
            .phases
            .assignments
            .get(id)
            .and_then(|x| x.effective(branch + 1))
        else {
            return true;
        };
        let start = x.start.and_then(|id| c.phases.date(id)).unwrap_or(0);
        let end = x.end.and_then(|id| c.phases.date(id)).unwrap_or(u32::MAX);
        start <= w.0 && end >= w.1
    })
}
fn overlaps(a: (u32, u32), b: (u32, u32)) -> bool {
    a.0 < b.1 && b.0 < a.1
}
impl Book {
    pub fn validate(&self, c: &Context) -> Result<(), String> {
        if self.schema != 1
            || !(1900..=2200).contains(&self.base_year)
            || !(1..=30).contains(&self.years)
            || self.policies.len() > 256
            || self.annual_limit_rub > 1_000_000_000_000
            || self.total_limit_rub > 30_000_000_000_000
            || !self.budget_basis.valid()
            || !self.budget_basis.conditional
        {
            return Err("S6: неверная схема, горизонт или условный бюджет".into());
        }
        let ids: BTreeSet<_> = self.policies.iter().map(|p| p.id).collect();
        if ids.len() != self.policies.len() || ids.contains(&0) || ids.contains(&u64::MAX) {
            return Err("S6: повторяющийся ID решения".into());
        }
        for p in &self.policies {
            if p.name.trim().is_empty()
                || p.name.chars().count() > 120
                || p.priority > 100
                || !phases::valid_date(p.start)
                || p.start < yearly(self.base_year)
                || p.end
                    .is_some_and(|d| !phases::valid_date(d) || d <= p.start)
                || p.phase.is_some_and(|id| c.phases.date(id) != Some(p.start))
                || p.depends_on.len() > 32
                || p.authority_assumption.trim().is_empty()
                || p.authority_assumption.chars().count() > 500
                || !p.provenance.valid()
                || !p.provenance.conditional
                || [p.setup_capex_rub, p.annual_capex_rub, p.annual_opex_rub]
                    .iter()
                    .any(|&x| x > 1_000_000_000_000)
            {
                return Err(format!(
                    "S6: решение {} — даты, этап, полномочия/допущение или стоимость",
                    p.id
                ));
            }
            let scopes = |x: &Vec<u64>, allowed: &BTreeSet<u64>| {
                !x.is_empty()
                    && x.len() <= 64
                    && x.iter().all(|id| allowed.contains(id))
                    && x.iter().collect::<BTreeSet<_>>().len() == x.len()
            };
            let valid = match (&p.scope, &p.effect) {
                (Scope::District, Effect::Housing { units_per_year }) => {
                    (1..=100_000).contains(units_per_year)
                        && p.start % 10000 == 101
                        && p.end.is_none_or(|d| d % 10000 == 101)
                }
                (
                    Scope::District,
                    Effect::Jobs {
                        sector,
                        jobs_per_year,
                    },
                ) => {
                    *sector < 4
                        && (1..=100_000).contains(jobs_per_year)
                        && p.start % 10000 == 101
                        && p.end.is_none_or(|d| d % 10000 == 101)
                }
                (Scope::Settlements(x), Effect::Service { annual_slots_each }) => {
                    scopes(x, &c.settlements) && (1..=100_000).contains(annual_slots_each)
                }
                (Scope::Roads(x), Effect::CloseRoads) => scopes(x, &c.roads),
                _ => false,
            };
            if !valid {
                return Err(format!("S6: решение {} — неверный тип/область, отсутствие объекта или S5 дата не 1 января",p.id));
            }
            let mut seen = BTreeSet::new();
            if p.depends_on
                .iter()
                .any(|id| *id == p.id || !ids.contains(id) || !seen.insert(id))
            {
                return Err(format!("S6: неверная зависимость {}", p.id));
            }
        }
        let mut done = BTreeSet::new();
        loop {
            let before = done.len();
            for p in &self.policies {
                if p.depends_on.iter().all(|d| done.contains(d)) {
                    done.insert(p.id);
                }
            }
            if done.len() == ids.len() {
                break;
            }
            if done.len() == before {
                return Err("S6: цикл зависимостей решений".into());
            }
        }
        Ok(())
    }
    pub fn plan(&self, c: &Context) -> Result<Plan, String> {
        self.validate(c)?;
        let mut branches: [Vec<Year>; 2] = [vec![], vec![]];
        let mut sorted: Vec<_> = self.policies.iter().collect();
        sorted.sort_by_key(|p| (std::cmp::Reverse(p.priority), p.id));
        for branch in 0..2 {
            let mut setup_paid = BTreeSet::<u64>::new();
            let mut spent_total = 0u64;
            for year in self.base_year..self.base_year + self.years {
                let mut decisions = BTreeMap::<u64, Decision>::new();
                let mut eligible = vec![];
                let mut accepted_keys: Vec<(u64, (u32, u32), Vec<Key>)> = vec![];
                // Priority then stable ID. Resolve overlapping same resource first;
                // no silent fallback when a winning policy later fails budget/dependency.
                for p in &sorted {
                    let w = window(p, year);
                    let status = if !p.enabled {
                        Status::Disabled
                    } else if !p.branch.includes(branch) {
                        Status::OtherBranch
                    } else if let Some(w) = w {
                        if !scope_available(p, c, branch, w) {
                            Status::ScopeUnavailable
                        } else {
                            let pk = keys(p);
                            if let Some((winner, _, _)) =
                                accepted_keys.iter().find(|(_, old, ks)| {
                                    overlaps(*old, w) && ks.iter().any(|k| pk.contains(k))
                                })
                            {
                                Status::Conflict { winner: *winner }
                            } else {
                                accepted_keys.push((p.id, w, pk));
                                eligible.push(*p);
                                Status::Applied
                            }
                        }
                    } else {
                        Status::Outside
                    };
                    let (start, end, days) = w.map_or((None, None, 0), |(a, b)| {
                        (Some(a), Some(b), day_number(b) - day_number(a))
                    });
                    decisions.insert(
                        p.id,
                        Decision {
                            policy: p.id,
                            status,
                            active_start: start,
                            active_end: end,
                            days,
                            capex_rub: 0,
                            opex_rub: 0,
                        },
                    );
                }
                let mut pending: BTreeSet<_> = eligible.iter().map(|p| p.id).collect();
                let mut funded = BTreeSet::new();
                let (mut capex, mut opex) = (0u64, 0u64);
                let mut effect = economy::AnnualEffect::default();
                while !pending.is_empty() {
                    let p = *eligible
                        .iter()
                        .find(|p| {
                            pending.contains(&p.id)
                                && p.depends_on.iter().all(|d| !pending.contains(d))
                        })
                        .ok_or("S6 dependency ordering")?;
                    pending.remove(&p.id);
                    let w = window(p, year).unwrap();
                    let dep = p
                        .depends_on
                        .iter()
                        .find(|&&id| {
                            !funded.contains(&id)
                                || decisions.get(&id).is_none_or(|d| {
                                    d.active_start.unwrap_or(u32::MAX) > w.0
                                        || d.active_end.unwrap_or(0) < w.1
                                })
                        })
                        .copied();
                    if let Some(id) = dep {
                        decisions.get_mut(&p.id).unwrap().status =
                            Status::Dependency { policy: id };
                        continue;
                    }
                    let days = day_number(w.1) - day_number(w.0);
                    let length = day_number(yearly(year + 1)) - day_number(yearly(year));
                    let prorate = |v: u64| {
                        v.checked_mul(u64::from(days))
                            .expect("bounded cost")
                            .div_ceil(u64::from(length))
                    };
                    let setup = if setup_paid.contains(&p.id) {
                        0
                    } else {
                        p.setup_capex_rub
                    };
                    let capital = setup + prorate(p.annual_capex_rub);
                    let operating = prorate(p.annual_opex_rub);
                    let cost = capital + operating;
                    if capex + opex + cost > self.annual_limit_rub
                        || spent_total + capex + opex + cost > self.total_limit_rub
                    {
                        decisions.get_mut(&p.id).unwrap().status = Status::Budget;
                        continue;
                    }
                    capex += capital;
                    opex += operating;
                    setup_paid.insert(p.id);
                    funded.insert(p.id);
                    let d = decisions.get_mut(&p.id).unwrap();
                    d.capex_rub = capital;
                    d.opex_rub = operating;
                    match p.effect {
                        Effect::Housing { units_per_year } => effect.housing_units = units_per_year,
                        Effect::Jobs {
                            sector,
                            jobs_per_year,
                        } => effect.jobs[sector as usize] = jobs_per_year,
                        _ => {}
                    }
                }
                spent_total += capex + opex;
                branches[branch].push(Year {
                    year,
                    decisions: decisions.into_values().collect(),
                    capex_rub: capex,
                    opex_rub: opex,
                    annual_balance_rub: self.annual_limit_rub - capex - opex,
                    total_balance_rub: self.total_limit_rub - spent_total,
                    effect,
                });
            }
        }
        Ok(Plan { branches })
    }
    pub fn active(&self, plan: &Plan, branch: usize, date: u32) -> Result<Active, String> {
        if branch > 1
            || !phases::valid_date(date)
            || date < yearly(self.base_year)
            || date >= yearly(self.base_year + self.years)
        {
            return Err("S6: дата вне горизонта".into());
        }
        let year = plan.branches[branch]
            .get((date / 10000 - self.base_year) as usize)
            .ok_or("S6 plan horizon mismatch")?;
        let mut active = Active::default();
        for d in &year.decisions {
            if d.status != Status::Applied
                || !d
                    .active_start
                    .zip(d.active_end)
                    .is_some_and(|(a, b)| a <= date && date < b)
            {
                continue;
            }
            let p = self
                .policies
                .iter()
                .find(|p| p.id == d.policy)
                .ok_or("S6 plan policy mismatch")?;
            active.policy_ids.push(p.id);
            match (&p.scope, &p.effect) {
                (Scope::Settlements(ids), Effect::Service { annual_slots_each }) => {
                    for id in ids {
                        active.services.insert(*id, *annual_slots_each);
                    }
                }
                (Scope::Roads(ids), Effect::CloseRoads) => active.roads.extend(ids),
                _ => {}
            }
        }
        Ok(active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(id: u64, effect: Effect, scope: Scope) -> Policy {
        Policy {
            id,
            name: format!("P{id}"),
            enabled: true,
            branch: Branch::A,
            scope,
            effect,
            priority: 50,
            start: 20260101,
            end: Some(20280101),
            phase: None,
            depends_on: vec![],
            setup_capex_rub: 100,
            annual_capex_rub: 100,
            annual_opex_rub: 100,
            authority_assumption: "conditional regional/provider agreement".into(),
            provenance: Book::default().budget_basis,
        }
    }
    fn context() -> Context {
        Context {
            settlements: BTreeSet::from([10, 11]),
            roads: BTreeSet::from([20, 21]),
            phases: phases::Book::default(),
        }
    }
    fn d(y: &Year, id: u64) -> &Decision {
        y.decisions.iter().find(|d| d.policy == id).unwrap()
    }
    #[test]
    fn no_policy_s5_exact_and_expiry() {
        let mut book = Book::default();
        book.years = 4;
        let ctx = context();
        let cfg = economy::Config {
            years: 4,
            ..Default::default()
        };
        let pr = book.budget_basis.clone();
        let basis = economy::Basis {
            year: 2025,
            population: 20875,
            female: 11094,
            age_weights: [180, 240, 370, 210],
            population_basis: pr.clone(),
            sex_basis: pr.clone(),
            age_basis: pr,
        };
        let empty = book.plan(&ctx).unwrap();
        let base = economy::solve(&basis, &cfg).unwrap();
        assert_eq!(
            base,
            economy::solve_scheduled(
                &basis,
                &cfg,
                &empty.branches[0]
                    .iter()
                    .map(|y| y.effect)
                    .collect::<Vec<_>>()
            )
            .unwrap()
        );
        book.policies.push(p(
            1,
            Effect::Housing { units_per_year: 20 },
            Scope::District,
        ));
        let plan = book.plan(&ctx).unwrap();
        let a = economy::solve_scheduled(
            &basis,
            &cfg,
            &plan.branches[0]
                .iter()
                .map(|y| y.effect)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(a.years[1], base.years[1]);
        assert_eq!(a.years[2].dwelling_stock, base.years[2].dwelling_stock + 20);
        assert_eq!(a.years[4].dwelling_stock, base.years[4].dwelling_stock + 40);
        assert_eq!(a.years[4].units_built, base.years[4].units_built);
        assert_eq!(plan.branches[0][1].capex_rub, 200);
        assert_eq!(plan.branches[0][2].capex_rub, 100);
        assert_eq!(plan.branches[0][3].capex_rub, 0);
    }
    #[test]
    fn priority_budget_no_fallback_and_dependency() {
        let mut b = Book {
            annual_limit_rub: 300,
            total_limit_rub: 500,
            ..Default::default()
        };
        let a = p(1, Effect::Housing { units_per_year: 12 }, Scope::District);
        let mut winner = p(2, Effect::Housing { units_per_year: 30 }, Scope::District);
        winner.priority = 100;
        let mut child = p(
            3,
            Effect::Jobs {
                sector: 0,
                jobs_per_year: 9,
            },
            Scope::District,
        );
        child.depends_on = vec![2];
        b.policies = vec![child, a, winner];
        let r = b.plan(&context()).unwrap();
        let y = &r.branches[0][1];
        assert_eq!(d(y, 1).status, Status::Conflict { winner: 2 });
        assert_eq!(d(y, 2).status, Status::Applied);
        assert_eq!(d(y, 3).status, Status::Budget);
        assert_eq!(y.annual_balance_rub, 0);
        assert_eq!(r.branches[0][2].total_balance_rub, 0);
        assert_eq!(r.branches[1][1].capex_rub, 0);
        b.annual_limit_rub = 200;
        let r = b.plan(&context()).unwrap();
        let y = &r.branches[0][1];
        assert_eq!(d(y, 2).status, Status::Budget);
        assert_eq!(d(y, 3).status, Status::Dependency { policy: 2 });
        assert_eq!(d(y, 1).status, Status::Conflict { winner: 2 });
        assert_eq!(r, b.plan(&context()).unwrap());
    }
    #[test]
    fn calendar_scope_phase_and_active_snapshot() {
        let mut b = Book::default();
        let mut c = context();
        c.phases.stages.push(phases::Stage {
            id: 7,
            name: "I".into(),
            date: 20260201,
        });
        let mut service = p(
            1,
            Effect::Service {
                annual_slots_each: 400,
            },
            Scope::Settlements(vec![10, 11]),
        );
        service.start = 20260201;
        service.end = Some(20260301);
        service.phase = Some(7);
        service.setup_capex_rub = 0;
        service.annual_capex_rub = 0;
        service.annual_opex_rub = 365;
        let mut road = p(2, Effect::CloseRoads, Scope::Roads(vec![20, 21]));
        road.branch = Branch::B;
        b.policies = vec![service, road];
        let r = b.plan(&c).unwrap();
        assert_eq!(d(&r.branches[0][1], 1).days, 28);
        assert_eq!(d(&r.branches[0][1], 1).opex_rub, 28);
        assert_eq!(
            b.active(&r, 0, 20260210).unwrap().services,
            BTreeMap::from([(10, 400), (11, 400)])
        );
        assert!(b.active(&r, 0, 20260301).unwrap().services.is_empty());
        assert_eq!(
            b.active(&r, 1, 20260210).unwrap().roads,
            BTreeSet::from([20, 21])
        );
        let live = BTreeSet::from([10, 11]);
        c.phases
            .set(
                10,
                1,
                Some(phases::Lifecycle {
                    end: Some(7),
                    ..Default::default()
                }),
                &live,
            )
            .unwrap();
        let r = b.plan(&c).unwrap();
        assert_eq!(d(&r.branches[0][1], 1).status, Status::ScopeUnavailable);
        b.policies[0].phase = Some(8);
        assert!(b.plan(&c).is_err());
    }
    #[test]
    fn malformed_policies_rejected() {
        let mut b = Book::default();
        b.policies = vec![p(
            1,
            Effect::Jobs {
                sector: 5,
                jobs_per_year: 10,
            },
            Scope::District,
        )];
        assert!(b.plan(&context()).is_err());
        b.policies = vec![p(1, Effect::CloseRoads, Scope::Roads(vec![999]))];
        assert!(b.plan(&context()).is_err());
        b.policies = vec![
            p(1, Effect::Housing { units_per_year: 10 }, Scope::District),
            p(
                2,
                Effect::Jobs {
                    sector: 0,
                    jobs_per_year: 10,
                },
                Scope::District,
            ),
        ];
        b.policies[0].depends_on = vec![2];
        b.policies[1].depends_on = vec![1];
        assert!(b.plan(&context()).is_err());
    }

    #[test]
    fn disabled_and_sequential_overlap_leap_year() {
        let c = context();
        let mut a = p(
            1,
            Effect::Service {
                annual_slots_each: 10,
            },
            Scope::Settlements(vec![10]),
        );
        a.start = 20280201;
        a.end = Some(20280301);
        a.setup_capex_rub = 0;
        a.annual_capex_rub = 0;
        a.annual_opex_rub = 366;
        let mut b = a.clone();
        b.id = 2;
        b.name = "sequential".into();
        b.start = 20280301;
        b.end = Some(20280401);
        b.branch = Branch::Both;
        let mut disabled = p(
            3,
            Effect::Housing {
                units_per_year: 100,
            },
            Scope::District,
        );
        disabled.enabled = false;
        let book = Book {
            policies: vec![disabled, b, a],
            ..Default::default()
        };
        let r = book.plan(&c).unwrap();
        let y = &r.branches[0][3];
        assert_eq!(d(y, 1).opex_rub, 29);
        assert_eq!(d(y, 2).opex_rub, 31);
        assert_eq!(d(y, 3).status, Status::Disabled);
        assert_eq!(y.effect, economy::AnnualEffect::default());
        let mut reversed = book.clone();
        reversed.policies.reverse();
        assert_eq!(r, reversed.plan(&c).unwrap());
        assert_eq!(book.active(&r, 0, 20280229).unwrap().policy_ids, vec![1]);
        assert_eq!(book.active(&r, 0, 20280301).unwrap().policy_ids, vec![2]);
        assert!(book.active(&r, 1, 20280229).unwrap().policy_ids.is_empty());
    }
    #[test]
    fn dependency_must_cover_whole_interval() {
        let mut first = p(
            1,
            Effect::Service {
                annual_slots_each: 10,
            },
            Scope::Settlements(vec![10]),
        );
        first.start = 20260201;
        first.end = Some(20260301);
        let mut child = p(
            2,
            Effect::Service {
                annual_slots_each: 10,
            },
            Scope::Settlements(vec![11]),
        );
        child.start = 20260215;
        child.end = Some(20260401);
        child.depends_on = vec![1];
        let b = Book {
            policies: vec![first, child],
            ..Default::default()
        };
        let r = b.plan(&context()).unwrap();
        assert_eq!(
            d(&r.branches[0][1], 2).status,
            Status::Dependency { policy: 1 }
        );
    }
}
