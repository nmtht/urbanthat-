use crate::{new_id, Profile};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandKind {
    Travel,
    Bus,
    Brt,
    Tram,
    Rail,
    Cycle,
    Parking,
    Median,
    Planting,
    Sidewalk,
}

impl BandKind {
    pub const ALL: [Self; 10] = [
        Self::Travel,
        Self::Bus,
        Self::Brt,
        Self::Tram,
        Self::Rail,
        Self::Cycle,
        Self::Parking,
        Self::Median,
        Self::Planting,
        Self::Sidewalk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Travel => "Полоса движения",
            Self::Bus => "Автобусная полоса",
            Self::Brt => "Полоса BRT",
            Self::Tram => "Трамвайный путь",
            Self::Rail => "Ж/д путь",
            Self::Cycle => "Велодорожка",
            Self::Parking => "Парковка",
            Self::Median => "Разделитель",
            Self::Planting => "Озеленение",
            Self::Sidewalk => "Тротуар",
        }
    }

    pub fn default_width(self) -> f32 {
        match self {
            Self::Travel | Self::Bus | Self::Tram => 3.25,
            Self::Brt => 3.75,
            Self::Rail => 4.0,
            Self::Parking => 2.25,
            Self::Cycle | Self::Median | Self::Planting | Self::Sidewalk => 2.0,
        }
    }

    pub fn is_track(self) -> bool {
        matches!(self, Self::Tram | Self::Rail)
    }

    fn carriageway(self) -> bool {
        !matches!(self, Self::Median | Self::Planting | Self::Sidewalk)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub id: u64,
    pub kind: BandKind,
    pub width: f32,
}

impl Band {
    pub fn new(kind: BandKind, width: f32) -> Self {
        Self {
            id: new_id(),
            kind,
            width,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CrossSection {
    // Side bands are stored from the center outward. Offsets follow the street from start to end, with negative offsets on the left.
    pub left: Vec<Band>,
    pub center: Vec<Band>,
    pub right: Vec<Band>,
}

#[derive(Clone, Copy)]
pub struct BandSpan {
    pub kind: BandKind,
    pub min: f32,
    pub max: f32,
}

impl BandSpan {
    pub fn center(self) -> f32 {
        (self.min + self.max) * 0.5
    }
}

impl CrossSection {
    pub const MAX_BANDS: usize = 32;

    pub fn len(&self) -> usize {
        self.left.len() + self.center.len() + self.right.len()
    }

    pub fn from_legacy(profile: &Profile) -> Self {
        let mut section = Self::default();
        for _ in 0..profile.lanes / 2 {
            section
                .left
                .push(Band::new(BandKind::Travel, profile.lane_width));
            section
                .right
                .push(Band::new(BandKind::Travel, profile.lane_width));
        }
        let track = match profile.rail {
            1 => Some(BandKind::Tram),
            2 => Some(BandKind::Rail),
            _ => None,
        };
        if let Some(track) = track {
            section
                .center
                .extend((0..2).map(|_| Band::new(track, profile.rail_width() * 0.5)));
        }
        if profile.lanes % 2 == 1 {
            section
                .center
                .push(Band::new(BandKind::Travel, profile.lane_width));
        }
        for side in [&mut section.left, &mut section.right] {
            for (kind, width) in [
                (
                    if profile.brt {
                        BandKind::Brt
                    } else {
                        BandKind::Bus
                    },
                    profile.transit_width() * 0.5,
                ),
                (BandKind::Parking, profile.parking),
                (BandKind::Cycle, profile.bike),
                (BandKind::Planting, profile.green),
                (BandKind::Sidewalk, profile.sidewalk),
            ] {
                if width > 0.0 {
                    side.push(Band::new(kind, width));
                }
            }
        }
        section
    }

    pub fn bands(&self) -> impl Iterator<Item = &Band> {
        self.left
            .iter()
            .rev()
            .chain(&self.center)
            .chain(&self.right)
    }

    pub fn bounds(&self) -> [f32; 2] {
        let center = self.center.iter().map(|band| band.width).sum::<f32>() * 0.5;
        let width = |side: &[Band]| side.iter().map(|band| band.width).sum::<f32>();
        [-center - width(&self.left), center + width(&self.right)]
    }

    pub fn spans(&self) -> impl Iterator<Item = BandSpan> + '_ {
        self.bands().scan(self.bounds()[0], |offset, band| {
            let min = *offset;
            *offset += band.width;
            Some(BandSpan {
                kind: band.kind,
                min,
                max: *offset,
            })
        })
    }

    pub fn carriageway_bounds(&self) -> [f32; 2] {
        let mut lanes = self.spans().filter(|span| span.kind.carriageway());
        let Some(first) = lanes.next() else {
            return [0.0, 0.0];
        };
        [first.min, lanes.last().map_or(first.max, |last| last.max)]
    }

    pub fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        (1..=Self::MAX_BANDS).contains(&self.len())
            && self.bands().all(|band| {
                band.id != 0
                    && ids.insert(band.id)
                    && band.width.is_finite()
                    && band.width > 0.0
                    && band.width <= 100.0
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadClass {
    Access,
    #[default]
    Local,
    Collector,
    Arterial,
    Expressway,
}

impl RoadClass {
    pub const ALL: [Self; 5] = [
        Self::Access,
        Self::Local,
        Self::Collector,
        Self::Arterial,
        Self::Expressway,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Access => "Проезд",
            Self::Local => "Местная",
            Self::Collector => "Сборная",
            Self::Arterial => "Магистраль",
            Self::Expressway => "Скоростная",
        }
    }

    pub fn from_highway(tag: Option<&str>) -> Self {
        match tag {
            Some("motorway" | "motorway_link" | "trunk" | "trunk_link") => Self::Expressway,
            Some("primary" | "primary_link" | "secondary" | "secondary_link") => Self::Arterial,
            Some("tertiary" | "tertiary_link" | "unclassified") => Self::Collector,
            Some("service" | "track") => Self::Access,
            _ => Self::Local,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Both,
    Forward,
    Reverse,
}

impl Direction {
    pub const ALL: [Self; 3] = [Self::Both, Self::Forward, Self::Reverse];

    pub fn label(self) -> &'static str {
        match self {
            Self::Both => "Двустороннее",
            Self::Forward => "В одну сторону · от начала",
            Self::Reverse => "В одну сторону · от конца",
        }
    }

    pub fn from_osm(tag: Option<&str>, roundabout: bool) -> Self {
        match tag {
            Some("yes" | "true" | "1") => Self::Forward,
            Some("-1") => Self::Reverse,
            None if roundabout => Self::Forward,
            _ => Self::Both,
        }
    }
}

pub fn parse_speed_limit(value: &str) -> Option<u16> {
    let (number, factor) = match value.trim().strip_suffix("mph") {
        Some(number) => (number, 1.609_344),
        None => (value.trim().strip_suffix("km/h").unwrap_or(value), 1.0),
    };
    let speed = (number.trim().parse::<f32>().ok()? * factor).round();
    (1.0..=200.0).contains(&speed).then_some(speed as u16)
}

impl CrossSection {
    pub fn fit_travel(&mut self, target:f32)->bool {
        let lanes=self.bands().filter(|b|b.kind==BandKind::Travel).count();
        let fixed:f32=self.bands().filter(|b|b.kind!=BandKind::Travel).map(|b|b.width).sum();
        let width=(target-fixed)/lanes.max(1) as f32;
        if lanes==0 || !(0.25..=100.).contains(&width) {return false}
        for b in self.left.iter_mut().chain(&mut self.center).chain(&mut self.right) {
            if b.kind==BandKind::Travel {b.width=width;}
        }
        true
    }
}

impl CrossSection {
    // Add complete outer edges atomically. Preserve existing asymmetric designs.
    pub fn active_edges(&mut self)->bool {
        let mut next=self.clone();
        for side in [&mut next.left,&mut next.right] {
            if !side.iter().any(|b|b.kind==BandKind::Cycle) {
                let i=side.iter().position(|b|b.kind==BandKind::Sidewalk).unwrap_or(side.len());
                side.insert(i,Band::new(BandKind::Planting,0.8));
                side.insert(i+1,Band::new(BandKind::Cycle,1.8));
            }
            if !side.iter().any(|b|b.kind==BandKind::Sidewalk) {
                side.push(Band::new(BandKind::Sidewalk,2.2));
            }
        }
        if !next.valid() || next.len()==self.len(){return false}
        *self=next;
        true
    }
}

#[test]
fn mobility_section_width_and_edges(){
    let mut s=CrossSection::from_legacy(&Profile::default());
    assert!(s.active_edges());
    assert!(!s.active_edges());
    let saved=s.clone();
    assert!(!s.fit_travel(1.));
    assert_eq!(s,saved);
    assert!(s.fit_travel(16.));
    let [l,r]=s.bounds();
    assert!((r-l-16.).abs()<0.001);
    assert!(s.valid());
}
