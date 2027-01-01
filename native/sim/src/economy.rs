//! S5: deterministic annual aggregate stock/flow model, not a demographic forecast.
use crate::Provenance;
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "urbanthat-economy-s5/1";
pub const AGE_MAX: usize = 100;
pub const SECTORS: [&str; 4] = ["Сельское хозяйство", "Производство", "Услуги", "Бюджетные и прочие"];
// Price year is project metadata, not a kernel constant.

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basis {
    pub year: u32,
    pub population: u32,
    pub female: u32,
    /// Model share weights, ages 0–17, 18–39, 40–64, 65–100+.
    pub age_weights: [u32; 4],
    pub population_basis: Provenance,
    pub age_basis: Provenance,
    pub sex_basis: Provenance,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub years: u32,
    pub birth_per_1000_women: u32,
    pub death_per_1000_age: [u32; 4],
    pub migration_in_per_1000: u32,
    pub migration_out_per_1000: u32,
    pub household_size_x100: u32,
    pub initial_vacancy_per_1000: u32,
    pub annual_new_units: u32,
    pub annual_retired_units: u32,
    pub participation_per_1000: u32,
    pub sector_weights: [u32; 4],
    pub initial_jobs: [u32; 4],
    pub annual_jobs_delta: [i32; 4],
    pub monthly_wage_rub: [u32; 4],
    pub monthly_nonlabor_rub_per_person: u32,
    pub monthly_housing_cost_rub: u32,
    pub consumption_share_per_1000: u32,
    pub local_consumption_share_per_1000: u32,
    pub housing_unit_capex_rub: u32,
    pub provenance: Provenance,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            years: 10, birth_per_1000_women: 40, death_per_1000_age: [1, 3, 12, 60],
            migration_in_per_1000: 8, migration_out_per_1000: 15,
            household_size_x100: 240, initial_vacancy_per_1000: 60,
            annual_new_units: 40, annual_retired_units: 30, participation_per_1000: 680,
            sector_weights: [250, 150, 350, 250], initial_jobs: [1500, 1000, 2300, 1700],
            annual_jobs_delta: [0; 4], monthly_wage_rub: [35_000, 45_000, 40_000, 38_000],
            monthly_nonlabor_rub_per_person: 8_000, monthly_housing_cost_rub: 8_000,
            consumption_share_per_1000: 800, local_consumption_share_per_1000: 600,
            housing_unit_capex_rub: 2_000_000,
            provenance: Provenance {source:"S5 · редактируемое сценарное допущение".into(),vintage:"условные постоянные цены проекта".into(),basis:"Возрастные интенсивности, жильё, занятость, отраслевые места, доходы, расходы и инвестиции — модельные параметры, не фактические измерения.".into(),conditional:true},
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cohort { pub age: u8, pub female: u32, pub male: u32 }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Year {
    pub year: u32,
    pub cohorts: Vec<Cohort>,
    pub population: u32,
    pub births: u32,
    pub deaths: u32,
    pub in_migration: u32,
    pub out_migration: u32,
    pub households: u32,
    pub dwelling_stock: u32,
    pub units_built: u32,
    pub units_retired: u32,
    pub occupied: u32,
    pub vacant: u32,
    pub households_unhoused: u32,
    pub labor_force: u32,
    pub labor_by_sector: [u32; 4],
    pub jobs: [u32; 4],
    pub job_delta_realized: [i32; 4],
    pub matched: [u32; 4],
    pub unemployed: u32,
    pub unfilled: u32,
    pub wage_income_rub: u64,
    pub nonlabor_income_rub: u64,
    pub total_income_rub: u64,
    pub housing_expense_rub: u64,
    pub local_other_consumption_rub: u64,
    pub external_other_consumption_rub: u64,
    pub residual_income_rub: u64,
    pub housing_shortfall_rub: u64,
    /// Mean household model housing burden, not a distribution/poverty statistic.
    pub mean_housing_burden_per_1000: Option<u32>,
    pub private_housing_capex_rub: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report { pub basis: Basis, pub config: Config, pub years: Vec<Year> }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison { pub baseline: Report, pub a: Report, pub b: Report, pub sensitivity: Vec<Report> }

fn round(n:u64,d:u64)->u32 { ((n+d/2)/d) as u32 }
fn rate(n:u32,r:u32)->u32 {round(u64::from(n)*u64::from(r),1000)}
fn pop(cohorts:&[Cohort])->u32 {cohorts.iter().map(|x|x.female+x.male).sum()}
fn age_band(age:u8)->usize {match age{0..=17=>0,18..=39=>1,40..=64=>2,_=>3}}
/// Exact largest remainder, stable ties by input order. Zero weights require zero target.
fn allocate(n:u32, weights:&[u64])->Vec<u32> {
    let total:u64=weights.iter().sum();
    if total==0{return vec![0;weights.len()]}
    let mut out:Vec<u32>=weights.iter().map(|w| (u64::from(n)*w/total) as u32).collect();
    let mut order:Vec<usize>=(0..weights.len()).collect();
    order.sort_by_key(|&i|(std::cmp::Reverse(u64::from(n)*weights[i]%total),i));
    for i in order.into_iter().take((n-out.iter().sum::<u32>())as usize){out[i]+=1}
    out
}
fn initial(b:&Basis)->Vec<Cohort>{
    let a=allocate(b.female,&b.age_weights.map(u64::from));
    let m=allocate(b.population-b.female,&b.age_weights.map(u64::from));
    let mut rows=vec![];
    for (k,(lo,hi)) in [(0,17),(18,39),(40,64),(65,100)].into_iter().enumerate(){
        let size=hi-lo+1;
        let female=allocate(a[k],&vec![1;size]);let male=allocate(m[k],&vec![1;size]);
        for j in 0..size{rows.push(Cohort{age:(lo+j)as u8,female:female[j],male:male[j]})}
    } rows
}
fn mix_counts(c:&[Cohort])->Vec<u64>{
    c.iter().flat_map(|x|[u64::from(x.female),u64::from(x.male)]).collect()
}
fn validate(b:&Basis,c:&Config)->Result<(),String>{
    let bad = b.year<1900||b.year>2200||b.population==0||b.population>1_000_000||b.female>b.population||
    b.age_weights.iter().any(|&x|x>1000)||b.age_weights.iter().all(|&x|x==0)||!b.population_basis.valid()||!b.age_basis.valid()||!b.sex_basis.valid()||
    c.years==0||c.years>30||c.birth_per_1000_women>200||c.death_per_1000_age.iter().any(|&x|x>1000)||
    c.migration_in_per_1000>100||c.migration_out_per_1000>100|| !(100..=1000).contains(&c.household_size_x100)||
    c.initial_vacancy_per_1000>500||c.annual_new_units>100_000||c.annual_retired_units>100_000||c.participation_per_1000>1000||
    c.sector_weights.iter().any(|&x|x>1000)||c.sector_weights.iter().all(|&x|x==0)||c.initial_jobs.iter().any(|&x|x>1_000_000)||
    c.annual_jobs_delta.iter().any(|&x|!(-100_000..=100_000).contains(&x))||
    c.monthly_wage_rub.iter().any(|&x|x>10_000_000)||c.monthly_nonlabor_rub_per_person>10_000_000||c.monthly_housing_cost_rub>10_000_000||
    c.consumption_share_per_1000>1000||c.local_consumption_share_per_1000>1000||c.housing_unit_capex_rub>100_000_000||!c.provenance.valid()||!c.provenance.conditional;
    if bad{Err("S5: недопустимые параметры или отсутствует условный источник".into())}else{Ok(())}
}
fn summarize(year:u32, cohorts:Vec<Cohort>,c:&Config,stock:u32,jobs:[u32;4],job_delta_realized:[i32;4],flows:[u32;6])->Year{
    let population=pop(&cohorts);
    let households=(u64::from(population)*100).div_ceil(u64::from(c.household_size_x100)) as u32;
    let occupied=households.min(stock);
    let labor_force=rate(cohorts.iter().filter(|a|(18..=64).contains(&a.age)).map(|x|x.female+x.male).sum(),c.participation_per_1000);
    let counts=allocate(labor_force,&c.sector_weights.map(u64::from));
    let labor_by_sector=std::array::from_fn(|i|counts[i]);
    let matched=std::array::from_fn(|i|jobs[i].min(counts[i]));
    let work:u32=matched.iter().sum();
    let wage_income_rub=matched.iter().zip(c.monthly_wage_rub).map(|(n,w)|u64::from(*n)*u64::from(w)*12).sum();
    let nonlabor_income_rub=u64::from(population)*u64::from(c.monthly_nonlabor_rub_per_person)*12;
    let income=wage_income_rub+nonlabor_income_rub;
    let housing_target=u64::from(occupied)*u64::from(c.monthly_housing_cost_rub)*12;
    let housing_expense_rub=housing_target.min(income);
    let other=(income-housing_expense_rub)*u64::from(c.consumption_share_per_1000)/1000;
    let local=other*u64::from(c.local_consumption_share_per_1000)/1000;
    let burden=if income==0{None}else{Some(((u128::from(housing_target)*1000/u128::from(income)).min(u128::from(u32::MAX))) as u32)};
    Year{year,cohorts,population,births:flows[0],deaths:flows[1],in_migration:flows[2],out_migration:flows[3],households,dwelling_stock:stock,units_built:flows[4],units_retired:flows[5],occupied,vacant:stock-occupied,households_unhoused:households-occupied,labor_force,labor_by_sector,jobs,job_delta_realized,matched,unemployed:labor_force-work,unfilled:jobs.iter().sum::<u32>()-work,wage_income_rub,nonlabor_income_rub,total_income_rub:income,housing_expense_rub,local_other_consumption_rub:local,external_other_consumption_rub:other-local,residual_income_rub:income-housing_expense_rub-other,housing_shortfall_rub:housing_target-housing_expense_rub,mean_housing_burden_per_1000:burden,private_housing_capex_rub:u64::from(flows[4])*u64::from(c.housing_unit_capex_rub)}
}
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq,Serialize,Deserialize)]
pub struct AnnualEffect{pub housing_units:u32,pub jobs:[u32;4]}
pub fn solve(b:&Basis,c:&Config)->Result<Report,String>{solve_scheduled(b,c,&[])}
/// S6 applies audited annual additions to the same stock/flow model. Empty
/// schedule returns the exact S5 report; costs remain in the separate S6 ledger.
pub fn solve_scheduled(b:&Basis,c:&Config,effects:&[AnnualEffect])->Result<Report,String>{
    validate(b,c)?;
    if (!effects.is_empty()&&effects.len()!=c.years as usize)||effects.iter().any(|e|e.housing_units>100_000||e.jobs.iter().any(|&n|n>100_000)){return Err("S6: недопустимый годовой эффект".into())}
    let mut cohorts=initial(b);
    let households=(u64::from(b.population)*100).div_ceil(u64::from(c.household_size_x100));
    let mut stock=(households*1000).div_ceil(u64::from(1000-c.initial_vacancy_per_1000))as u32;
    let mut jobs=c.initial_jobs;
    let mut years=vec![summarize(b.year,cohorts.clone(),c,stock,jobs,[0;4],[0;6])];
    for offset in 1..=c.years{
        let prior=pop(&cohorts);
        // Round deaths by age/sex band, distribute exactly to single-year bins.
        let mut survivors=cohorts.clone();let mut deaths=0;
        for band in 0..4{
            let w:Vec<u64>=cohorts.iter().flat_map(|x|if age_band(x.age)==band{[u64::from(x.female),u64::from(x.male)]}else{[0,0]}).collect();
            let count=rate(w.iter().sum::<u64>()as u32,c.death_per_1000_age[band]);deaths+=count;
            let d=allocate(count,&w);
            for(i,x)in survivors.iter_mut().enumerate(){x.female-=d[i*2];x.male-=d[i*2+1]}
        }
        let births=rate(survivors.iter().filter(|x|(15..=49).contains(&x.age)).map(|x|x.female).sum(),c.birth_per_1000_women);
        let out=rate(pop(&survivors),c.migration_out_per_1000);
        let out_dist=allocate(out,&mix_counts(&survivors));
        for(i,x)in survivors.iter_mut().enumerate(){x.female-=out_dist[2*i];x.male-=out_dist[2*i+1]}
        let incoming=rate(prior,c.migration_in_per_1000);
        // Conditional migrant age/sex mix of resident cohort, not evidence of real migration profiles.
        let in_dist=allocate(incoming,&mix_counts(&cohorts));
        let mut next=(0..=AGE_MAX).map(|age|Cohort{age:age as u8,female:0,male:0}).collect::<Vec<_>>();
        for(i,x)in survivors.iter().enumerate(){let k=(i+1).min(AGE_MAX);next[k].female+=x.female;next[k].male+=x.male;}
        // Birth sex ratio 50/50 synthetic, stable odd remainder.
        next[0].female=births/2;next[0].male=births-next[0].female;
        for(i,x)in next.iter_mut().enumerate(){x.female+=in_dist[2*i];x.male+=in_dist[2*i+1]}
        if pop(&next)>5_000_000{return Err("S5: условный итог вышел за лимит модели 5 млн".into())}
        if u64::from(pop(&next))+u64::from(deaths)+u64::from(out)!=u64::from(prior)+u64::from(births)+u64::from(incoming){return Err("Нарушен баланс населения".into())}
        cohorts=next;
        let effect=effects.get((offset-1) as usize).copied().unwrap_or_default();
        let built=c.annual_new_units+effect.housing_units;
        let retired=stock.min(c.annual_retired_units);stock=stock-retired+built;
        let previous_jobs=jobs;
        for (i,(j,delta))in jobs.iter_mut().zip(c.annual_jobs_delta).enumerate(){*j=(*j as i64+i64::from(delta)+i64::from(effect.jobs[i])).max(0).min(5_000_000)as u32;}
        let realized=std::array::from_fn(|i|jobs[i] as i32-previous_jobs[i] as i32);
        let row=summarize(b.year+offset,cohorts.clone(),c,stock,jobs,realized,[births,deaths,incoming,out,built,retired]);
        years.push(row);
    }
    Ok(Report{basis:b.clone(),config:c.clone(),years})
}
pub fn compare(b:&Basis,base:&Config,a:&Config,c:&Config)->Result<Comparison,String>{
    if a.years!=base.years||c.years!=base.years||a.household_size_x100!=base.household_size_x100||c.household_size_x100!=base.household_size_x100||
    a.initial_vacancy_per_1000!=base.initial_vacancy_per_1000||c.initial_vacancy_per_1000!=base.initial_vacancy_per_1000||
    a.initial_jobs!=base.initial_jobs||c.initial_jobs!=base.initial_jobs{return Err("S5: A/B должны использовать общее исходное жильё, исходные места, размер семьи и горизонт".into())}
    let mut low=base.clone();low.migration_in_per_1000=base.migration_in_per_1000.saturating_mul(80)/100;low.migration_out_per_1000=base.migration_out_per_1000.saturating_mul(120)/100;low.migration_out_per_1000=low.migration_out_per_1000.min(100);
    let mut high=base.clone();high.migration_in_per_1000=(base.migration_in_per_1000.saturating_mul(120)/100).min(100);high.migration_out_per_1000=base.migration_out_per_1000.saturating_mul(80)/100;
    let (baseline,a,b_report)=(solve(b,base)?,solve(b,a)?,solve(b,c)?);
    if a.years[0]!=baseline.years[0]||b_report.years[0]!=baseline.years[0]{return Err("S5: неодинаковые исходные состояния A/B".into())}
    Ok(Comparison{baseline,a,b:b_report,sensitivity:vec![solve(b,&low)?,solve(b,&high)?]})
}

#[cfg(test)]
mod tests{
    use super::*;
    fn basis()->Basis{let p=Config::default().provenance;Basis{year:2025,population:20875,female:11094,age_weights:[180,240,370,210],population_basis:p.clone(),age_basis:p.clone(),sex_basis:p}}
    #[test]fn exact_stock_flow_and_repeat(){let b=basis();let c=Config::default();let r=solve(&b,&c).unwrap();assert_eq!(r,solve(&b,&c).unwrap());assert_eq!(r.years[0].population,20875);assert_eq!(r.years[0].cohorts.iter().map(|x|x.female).sum::<u32>(),11094);for w in r.years.windows(2){let(p,y)=(&w[0],&w[1]);assert_eq!(p.population+y.births+y.in_migration,y.population+y.deaths+y.out_migration);assert_eq!(p.dwelling_stock+y.units_built,y.dwelling_stock+y.units_retired);assert_eq!(y.dwelling_stock,y.occupied+y.vacant);assert_eq!(y.households,y.occupied+y.households_unhoused);assert_eq!(y.labor_force,y.unemployed+y.matched.iter().sum::<u32>());assert_eq!(y.jobs.iter().sum::<u32>(),y.unfilled+y.matched.iter().sum::<u32>());assert_eq!(y.total_income_rub,y.housing_expense_rub+y.local_other_consumption_rub+y.external_other_consumption_rub+y.residual_income_rub);}}
    #[test]fn no_flow_age_100_accumulates(){let mut c=Config::default();c.birth_per_1000_women=0;c.death_per_1000_age=[0;4];c.migration_in_per_1000=0;c.migration_out_per_1000=0;let r=solve(&basis(),&c).unwrap();assert!(r.years.iter().all(|x|x.population==20875));assert!(r.years.last().unwrap().cohorts[100].female>r.years[0].cohorts[100].female);}
    #[test]fn extinction_and_no_housing_or_jobs(){let mut c=Config::default();c.birth_per_1000_women=0;c.death_per_1000_age=[1000;4];c.migration_in_per_1000=0;c.migration_out_per_1000=0;c.initial_jobs=[0;4];c.annual_retired_units=100000;c.annual_new_units=0;let r=solve(&basis(),&c).unwrap();let y=&r.years[1];assert_eq!(y.population,0);assert_eq!(y.dwelling_stock,0);assert_eq!(y.mean_housing_burden_per_1000,None);}
    #[test]fn scenario_same_origin_and_sensitivity(){let c=Config::default();let mut a=c.clone();a.annual_new_units+=40;let mut b=c.clone();b.annual_jobs_delta[0]+=100;let r=compare(&basis(),&c,&a,&b).unwrap();assert_eq!(r.baseline.years[0],r.a.years[0]);assert_eq!(r.baseline.years[0],r.b.years[0]);assert!(r.a.years[10].dwelling_stock>r.baseline.years[10].dwelling_stock);assert!(r.b.years[10].jobs[0]>r.baseline.years[10].jobs[0]);assert!(r.sensitivity[0].years[10].population<=r.sensitivity[1].years[10].population);a.initial_jobs[0]+=1;assert!(compare(&basis(),&c,&a,&b).is_err());}
    #[test]fn validation_and_serde(){let mut c=Config::default();c.years=31;assert!(solve(&basis(),&c).is_err());let r=solve(&basis(),&Config::default()).unwrap();assert_eq!(r,serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap());}
}
