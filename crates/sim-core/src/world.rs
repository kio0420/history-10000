//! 不變的地圖，以及由 `world.bin` 建立的起始狀態。

use alloc::vec::Vec;

use crate::state::{Government, NO_POLITY, Polity, Regions, Status, Subsistence, UNREACHABLE};
use crate::{Fx, LoadError, State, bytes::Reader};

/// 起始勢力的 key 與地區 id 的上限，見 docs/DECISIONS.md 的 D03。
const MAX_START_KEY: u32 = 1 << 31;
const MAX_REGION_ID: u32 = 1 << 20;
const MAX_START_TREASURY: i64 = 1 << 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Terrain {
    Plain,
    Hills,
    Mountain,
    Steppe,
    Desert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EdgeKind {
    Land,
    River,
    Sea,
}

/// 地區的固定屬性。陣列依 `id` 遞增。
#[derive(Clone, Debug)]
pub struct Site {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub terrain: Terrain,
    pub coast: bool,
    pub river: bool,
    pub zone: u16,
    pub elevation: i32,
    /// 農業程度與收成皆為 1 時可養活的人口。
    pub base_land: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub to: u32,
    pub cost: u32,
    pub kind: EdgeKind,
}

#[derive(Clone, Debug)]
pub struct World {
    pub start_year: i32,
    pub zones: u32,
    pub sites: Vec<Site>,
    edge_start: Vec<u32>,
    edges: Vec<Edge>,
    start: State,
}

impl World {
    /// 與第 `region` 個地區相鄰的邊，順序固定。
    pub fn edges(&self, region: usize) -> &[Edge] {
        &self.edges[self.edge_start[region] as usize..self.edge_start[region + 1] as usize]
    }

    pub fn start(&self) -> &State {
        &self.start
    }

    pub fn from_bytes(data: &[u8]) -> Result<World, LoadError> {
        let mut r = Reader(data);
        if r.take(8)? != b"H10KWLD\x01" {
            return Err(LoadError("不是支援的世界檔"));
        }
        let start_year = r.i32()?;
        let zones = r.u32()?;
        let region_count = r.u32()?;
        let edge_count = r.u32()?;
        let polity_count = r.u32()?;

        let mut sites: Vec<Site> = Vec::new();
        let mut regions = Regions::default();
        let mut controller_keys = Vec::new();
        for _ in 0..region_count {
            let site = Site {
                id: r.u32()?,
                x: r.i32()?,
                y: r.i32()?,
                terrain: match r.u8()? {
                    0 => Terrain::Plain,
                    1 => Terrain::Hills,
                    2 => Terrain::Mountain,
                    3 => Terrain::Steppe,
                    4 => Terrain::Desert,
                    _ => return Err(LoadError("不認識的地形")),
                },
                coast: r.u8()? != 0,
                river: r.u8()? != 0,
                zone: r.u16()?,
                elevation: r.i32()?,
                base_land: r.u32()?,
            };
            if site.id >= MAX_REGION_ID || sites.last().is_some_and(|p| p.id >= site.id) {
                return Err(LoadError("地區 id 必須遞增且小於 2^20"));
            }
            if u32::from(site.zone) >= zones {
                return Err(LoadError("地區的氣候帶不存在"));
            }
            sites.push(site);
            regions.population.push(i64::from(r.u32()?));
            regions.agriculture.push(positive(r.i64()?)?);
            regions.harvest.push(Fx::ONE);
            regions.identity.push(r.u16()?);
            regions.loyalty.push(share(r.i64()?)?);
            regions.distance.push(UNREACHABLE);
            regions.control.push(Fx::ZERO);
            regions.conquest.push(Fx::ZERO);
            controller_keys.push(r.u32()?);
        }

        let mut raw_edges = Vec::new();
        for _ in 0..edge_count {
            let from = r.u32()?;
            let edge = Edge {
                to: r.u32()?,
                cost: r.u32()?,
                kind: match r.u8()? {
                    0 => EdgeKind::Land,
                    1 => EdgeKind::River,
                    2 => EdgeKind::Sea,
                    _ => return Err(LoadError("不認識的路線種類")),
                },
            };
            if from >= region_count || edge.to >= region_count || from == edge.to {
                return Err(LoadError("路線的端點不正確"));
            }
            if raw_edges
                .last()
                .is_some_and(|&(f, e): &(u32, Edge)| (f, e.to) >= (from, edge.to))
            {
                return Err(LoadError("路線必須依端點遞增且不重複"));
            }
            raw_edges.push((from, edge));
        }
        for (from, edge) in &raw_edges {
            let back = raw_edges.binary_search_by_key(&(edge.to, *from), |(f, e)| (*f, e.to));
            if back.is_err() {
                return Err(LoadError("路線必須雙向"));
            }
        }
        let edge_start = (0..=region_count)
            .map(|i| raw_edges.partition_point(|(f, _)| *f < i) as u32)
            .collect();
        let edges = raw_edges.into_iter().map(|(_, e)| e).collect();

        let mut polities: Vec<Polity> = Vec::new();
        for _ in 0..polity_count {
            let key = r.u32()?;
            if key >= MAX_START_KEY || polities.last().is_some_and(|p| p.key >= key) {
                return Err(LoadError("勢力 key 必須遞增且小於 2^31"));
            }
            polities.push(Polity {
                key,
                status: Status::Active,
                capital: r.u32()?,
                government: match r.u8()? {
                    0 => Government::CityState,
                    1 => Government::Kingdom,
                    2 => Government::Empire,
                    3 => Government::TribalLeague,
                    _ => return Err(LoadError("不認識的政體")),
                },
                subsistence: match r.u8()? {
                    0 => Subsistence::Farming,
                    1 => Subsistence::Nomadic,
                    2 => Subsistence::Mixed,
                    _ => return Err(LoadError("不認識的生計型態")),
                },
                cohesion: share(r.i64()?)?,
                legitimacy: share(r.i64()?)?,
                admin_capacity: positive(r.i64()?)?,
                military_org: positive(r.i64()?)?,
                ruler_skill: share(r.i64()?)?,
                treasury: match r.i64()? {
                    v @ 0..MAX_START_TREASURY => v,
                    _ => return Err(LoadError("起始財政必須介於 0 與 2^50")),
                },
                reign_years: 0,
                parent: NO_POLITY,
                founded_tick: 0,
            });
        }
        r.finish()?;

        for key in controller_keys {
            regions.controller.push(if key == NO_POLITY {
                NO_POLITY
            } else {
                polities
                    .binary_search_by_key(&key, |p| p.key)
                    .map_err(|_| LoadError("地區的控制者不存在"))? as u32
            });
        }
        let start = State {
            tick: 0,
            regions,
            polities,
            fallen: Vec::new(),
        };
        start.check()?;
        let mut world = World {
            start_year,
            zones,
            sites,
            edge_start,
            edges,
            start,
        };
        let mut start = world.start.clone();
        let everyone = alloc::vec![true; start.polities.len()];
        crate::rule::refresh_distance(&world, &mut start, &everyone);
        world.start = start;
        Ok(world)
    }
}

/// 介於 0 與 1 的比例。
fn share(raw: i64) -> Result<Fx, LoadError> {
    let v = Fx::from_raw(raw);
    if v < Fx::ZERO || v > Fx::ONE {
        return Err(LoadError("比例必須介於 0 與 1"));
    }
    Ok(v)
}

fn positive(raw: i64) -> Result<Fx, LoadError> {
    if raw <= 0 || raw > Fx::from_int(1000).raw() {
        return Err(LoadError("數值必須大於 0 且不超過 1000"));
    }
    Ok(Fx::from_raw(raw))
}
