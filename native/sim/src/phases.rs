//! Project-phase chronology, independent from S4 clock and S5 annual calculation.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap,BTreeSet,VecDeque};

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct Stage {pub id:u64,pub name:String,pub date:u32}
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub struct Lifecycle {
    /// None = explicitly present before the first project stage.
    pub start:Option<u64>,
    /// Status milestone. This does not create historical geometry versions.
    pub changed:Option<u64>,
    /// Exclusive terminal milestone (demolished/withdrawn).
    pub end:Option<u64>,
    pub depends_on:Vec<u64>,
}
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub struct Branches{pub base:Option<Lifecycle>,pub a:Option<Lifecycle>,pub b:Option<Lifecycle>}
impl Branches{
    pub fn explicit(&self,variant:usize)->Option<&Lifecycle>{match variant{1=>self.a.as_ref(),2=>self.b.as_ref(),_=>self.base.as_ref()}}
    pub fn effective(&self,variant:usize)->Option<&Lifecycle>{self.explicit(variant).or(self.base.as_ref())}
    pub fn set(&mut self,variant:usize,value:Option<Lifecycle>){match variant{1=>self.a=value,2=>self.b=value,_=>self.base=value}}
    fn empty(&self)->bool{self.base.is_none()&&self.a.is_none()&&self.b.is_none()}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum State{Unscheduled,Planned,Existing,Changed,Demolished}
impl State{
    pub fn index(self)->usize{match self{Self::Unscheduled=>0,Self::Planned=>1,Self::Existing=>2,Self::Changed=>3,Self::Demolished=>4}}
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct Book{pub schema:u32,pub stages:Vec<Stage>,pub assignments:BTreeMap<u64,Branches>}
impl Default for Book{fn default()->Self{Self{schema:1,stages:vec![],assignments:BTreeMap::new()}}}
pub fn valid_date(date:u32)->bool{
    let(y,m,d)=(date/10000,date/100%100,date%100);
    let days=match m{1|3|5|7|8|10|12=>31,4|6|9|11=>30,2=>if y%4==0&&(y%100!=0||y%400==0){29}else{28},_=>0};
    (1900..=2300).contains(&y)&&d>=1&&d<=days
}
impl Book{
    pub fn is_empty(&self)->bool{self.schema==1&&self.stages.is_empty()&&self.assignments.is_empty()}
    pub fn ordered(&self)->Vec<&Stage>{let mut v=self.stages.iter().collect::<Vec<_>>();v.sort_by_key(|s|(s.date,s.id));v}
    pub fn date(&self,id:u64)->Option<u32>{self.stages.iter().find(|s|s.id==id).map(|s|s.date)}
    pub fn next_id(&self)->Option<u64>{self.stages.iter().map(|s|s.id).max().unwrap_or(0).checked_add(1).filter(|&x|x<u64::MAX)}
    pub fn state(&self,id:u64,variant:usize,date:Option<u32>)->State{
        let Some(x)=self.assignments.get(&id).and_then(|x|x.effective(variant))else{return State::Unscheduled};
        let at=date.unwrap_or(0);
        if x.end.and_then(|s|self.date(s)).is_some_and(|d|at>=d){State::Demolished}
        else if x.start.and_then(|s|self.date(s)).is_some_and(|d|at<d){State::Planned}
        else if x.changed.and_then(|s|self.date(s)).is_some_and(|d|at>=d){State::Changed}
        else{State::Existing}
    }
    /// Physical deletion removes only dangling schedule references. Undo of the
    /// project snapshot restores schedules and dependencies together.
    pub fn retain(&mut self,live:&BTreeSet<u64>){
        self.assignments.retain(|id,_|live.contains(id));
        for branches in self.assignments.values_mut(){for x in [&mut branches.base,&mut branches.a,&mut branches.b].into_iter().flatten(){x.depends_on.retain(|id|live.contains(id));}}
        self.assignments.retain(|_,x|!x.empty());
    }
    pub fn remove_object(&mut self,id:u64){self.assignments.remove(&id);for branches in self.assignments.values_mut(){for x in [&mut branches.base,&mut branches.a,&mut branches.b].into_iter().flatten(){x.depends_on.retain(|&n|n!=id);}}}
    pub fn validate(&self,live:&BTreeSet<u64>)->Result<(),String>{
        if self.schema!=1||self.stages.len()>128||self.assignments.len()>200000{return Err("Этапы: неподдерживаемая схема/лимит".into())}
        let mut names=BTreeSet::new();let mut dates=BTreeSet::new();let mut ids=BTreeMap::new();
        for s in &self.stages{
            if s.id==0||s.id==u64::MAX||!valid_date(s.date)||s.name.trim().is_empty()||s.name.chars().count()>120||!names.insert(s.name.trim().to_lowercase())||!dates.insert(s.date)||ids.insert(s.id,s.date).is_some(){return Err("Этапы: уникальные ID, название и календарная дата обязательны (разные даты)".into())}
        }
        for(&obj,b)in &self.assignments{
            if !live.contains(&obj)||b.empty(){return Err("Этапы: назначение отсутствующего объекта".into())}
            for x in [&b.base,&b.a,&b.b].into_iter().flatten(){
                let get=|id:Option<u64>|->Result<Option<u32>,String>{id.map(|s|ids.get(&s).copied().ok_or_else(||"Этап не существует".into())).transpose()};
                let(start,changed,end)=(get(x.start)?.unwrap_or(0),get(x.changed)?,get(x.end)?);
                if end.is_some_and(|d|d<=start)||changed.is_some_and(|d|d<start||end.is_some_and(|e|d>=e)){return Err("Дата изменения/снятия должна соответствовать сроку существования объекта".into())}
                let mut unique=BTreeSet::new();
                if x.depends_on.len()>64||x.depends_on.iter().any(|&id|id==obj||!live.contains(&id)||!unique.insert(id)){return Err("Неверная зависимость (сам объект, отсутствующий ID, повтор или лимит)".into())}
            }
        }
        for variant in 0..3{
            let mut inbound=BTreeMap::<u64,usize>::new();let mut outgoing=BTreeMap::<u64,Vec<u64>>::new();
            for(&obj,b)in &self.assignments{
                let Some(x)=b.effective(variant)else{continue};
                inbound.entry(obj).or_insert(0);
                let at=x.start.or(x.changed).and_then(|s|ids.get(&s).copied()).unwrap_or(0);
                for &dep in &x.depends_on{
                    let Some(d)=self.assignments.get(&dep).and_then(|b|b.effective(variant))else{return Err("Задайте явный жизненный цикл объекта-зависимости в этой ветке".into())};
                    let start=d.start.and_then(|s|ids.get(&s).copied()).unwrap_or(0);
                    let end=d.end.and_then(|s|ids.get(&s).copied()).unwrap_or(u32::MAX);
                    if start>at||end<=at{return Err("Зависимость должна существовать к началу/изменению объекта".into())}
                    *inbound.entry(obj).or_insert(0)+=1;inbound.entry(dep).or_insert(0);outgoing.entry(dep).or_default().push(obj);
                }
            }
            let mut queue:VecDeque<u64>=inbound.iter().filter_map(|(&id,&n)|(n==0).then_some(id)).collect();let mut visited=0;
            while let Some(id)=queue.pop_front(){visited+=1;if let Some(children)=outgoing.get(&id){for child in children{let v=inbound.get_mut(child).unwrap();*v-=1;if *v==0{queue.push_back(*child);}}}}
            if visited!=inbound.len(){return Err("Цикл зависимостей этапов".into())}
        }
        Ok(())
    }
    /// Atomic user edit, validation includes all inherited scenario branches.
    pub fn set(&mut self,id:u64,variant:usize,lifecycle:Option<Lifecycle>,live:&BTreeSet<u64>)->Result<(),String>{
        if variant>2{return Err("Неизвестная ветка этапов".into())}
        let mut candidate=self.clone();candidate.assignments.entry(id).or_default().set(variant,lifecycle);candidate.assignments.retain(|_,x|!x.empty());candidate.validate(live)?;*self=candidate;Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn book()->Book{Book{stages:vec![Stage{id:2,name:"II".into(),date:20300101},Stage{id:1,name:"I".into(),date:20280101},Stage{id:3,name:"III".into(),date:20320101}],..Default::default()}}
    #[test]fn states_inheritance_and_order(){
        let live=BTreeSet::from([11,12]);let mut b=book();
        b.set(11,0,Some(Lifecycle{start:Some(1),changed:Some(2),end:Some(3),..Default::default()}),&live).unwrap();
        assert_eq!(b.ordered()[0].id,1);assert_eq!(b.state(11,0,None),State::Planned);assert_eq!(b.state(11,1,Some(20280101)),State::Existing);assert_eq!(b.state(11,1,Some(20300101)),State::Changed);assert_eq!(b.state(11,0,Some(20320101)),State::Demolished);assert_eq!(b.state(12,0,None),State::Unscheduled);
        b.set(11,1,Some(Lifecycle::default()),&live).unwrap();assert_eq!(b.state(11,1,None),State::Existing);assert_eq!(b.state(11,2,None),State::Planned);
        assert_eq!(b,serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap());
    }
    #[test]fn dependency_date_cycle_and_atomic_rejection(){let live=BTreeSet::from([1,2]);let mut b=book();b.set(1,0,Some(Lifecycle{start:Some(1),..Default::default()}),&live).unwrap();b.set(2,0,Some(Lifecycle{start:Some(2),depends_on:vec![1],..Default::default()}),&live).unwrap();let before=b.clone();assert!(b.set(1,0,Some(Lifecycle{start:Some(3),..Default::default()}),&live).is_err());assert_eq!(b,before);assert!(b.set(1,0,Some(Lifecycle{start:Some(2),depends_on:vec![2],..Default::default()}),&live).is_err());assert_eq!(b,before);assert!(b.set(1,1,Some(Lifecycle{end:Some(2),..Default::default()}),&live).is_err());assert_eq!(b,before);b.remove_object(1);b.validate(&BTreeSet::from([2])).unwrap();assert!(b.assignments[&2].base.as_ref().unwrap().depends_on.is_empty());}
    #[test]fn bad_dates_ranges_and_ids(){let live=BTreeSet::from([1]);let mut b=book();assert!(valid_date(20240229));assert!(!valid_date(21000229));assert!(!valid_date(20261301));assert!(b.set(1,0,Some(Lifecycle{start:Some(2),end:Some(1),..Default::default()}),&live).is_err());assert!(b.set(2,0,Some(Lifecycle::default()),&live).is_err());b.stages[1].date=b.stages[0].date;assert!(b.validate(&live).is_err());}
}
