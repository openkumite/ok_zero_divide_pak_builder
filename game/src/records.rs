//! What the game keeps between sessions: the disc's two rankings and how each unit did against the others.
use crate::{COUNT, sdk};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Rank {
    /// Ticks or points.
    pub value: u32,
    pub name: String,
    pub unit: usize,
    pub level: usize,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Unit {
    pub used: u32,
    /// Matches won in a row: now and at most.
    pub beats: [u32; 2],
    /// Won, lost and drawn against each unit.
    pub against: [[u32; 3]; COUNT],
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The fastest round in ticks.
    pub time: u32,
    pub count: u32,
    /// Seconds.
    pub played: u32,
    /// By time, then by score.
    pub ranks: [Vec<Rank>; 2],
    pub units: [Unit; COUNT],
}
/// Each of the disc's first ranks: whose time, whose score, the points, and the level.
const FIRST: [(&str, &str, u32, usize); 16] = [
    ("ZOOM", "ZOOM", 30000, 0),
    ("ZERO", "ZERO", 25000, 1),
    ("DIVIDE", "DIVIDE", 20000, 2),
    ("FOR", "FOR", 15000, 0),
    ("PLAY", "PLAY", 10000, 1),
    ("STATION", "STATION", 9500, 2),
    ("3D", "3D", 9000, 0),
    ("BATTLE", "BATTLE", 8500, 1),
    ("ACTION", "ACTION", 8000, 2),
    ("GAME", "GAME", 7500, 0),
    ("S.K.", "A.S.", 7000, 1),
    ("T.M.", "M.F.", 6500, 2),
    ("U.G.", "Y.O.", 6000, 0),
    ("T.T.", "H.O.", 5500, 1),
    ("A.O.", "H.S.", 5000, 2),
    ("Y.S.", "J.T.", 4500, 0),
];
impl Default for Saved {
    fn default() -> Self {
        let ranks = [0, 1].map(|score| {
            let rank = |(n, first): (usize, &(&str, &str, u32, usize))| Rank {
                value: if score == 1 { first.2 } else { (20 + 2 * n as u32) * 3600 },
                name: if score == 1 { first.1 } else { first.0 }.into(),
                unit: n % crate::STANDARD,
                level: first.3,
            };
            FIRST.iter().enumerate().map(rank).collect()
        });
        Self { time: 59 * 60 + 58, count: 0, played: 0, ranks, units: Default::default() }
    }
}
impl Saved {
    const FILE: &str = "record.json";
    pub fn load() -> Self {
        let saved: Option<Self> = sdk::saved(Self::FILE).and_then(|data| serde_json::from_slice(&data).ok());
        // (a changed file must not break the pages)
        let whole = |r: &Rank| r.unit < COUNT && r.level < 3;
        saved.filter(|s| s.ranks.iter().all(|r| r.len() == FIRST.len() && r.iter().all(whole))).unwrap_or_default()
    }
    pub fn save(&mut self) {
        self.count += 1;
        if let Ok(data) = serde_json::to_vec(self) {
            sdk::save(Self::FILE, &data);
        }
    }
    /// The places a time and a score would take.
    pub fn places(&self, [time, score]: [u32; 2]) -> [Option<usize>; 2] {
        let [times, scores] = &self.ranks;
        [times.iter().position(|r| time < r.value), scores.iter().position(|r| score > r.value)]
    }
    pub fn enter(&mut self, values: [u32; 2], name: &str, unit: usize, level: usize) {
        for ((place, ranks), value) in self.places(values).into_iter().zip(&mut self.ranks).zip(values) {
            if let Some(n) = place {
                ranks.insert(n, Rank { value, name: name.into(), unit, level });
                ranks.truncate(FIRST.len());
            }
        }
    }
    /// Counts a match of two players.
    pub fn fought(&mut self, units: [usize; 2], winner: Option<usize>) {
        for (i, unit) in units.into_iter().enumerate() {
            let how = winner.map_or(2, |w| usize::from(w != i));
            let u = &mut self.units[unit];
            u.used += 1;
            u.against[units[1 - i]][how] += 1;
            u.beats[0] = if how == 0 { u.beats[0] + 1 } else { 0 };
            u.beats[1] = u.beats[1].max(u.beats[0]);
        }
    }
}

#[test]
fn records_keep_the_best() {
    let mut s = Saved::default();
    assert_eq!(s.places([48 * 3600, 5000]), [Some(15), Some(15)]);
    assert_eq!(s.places([50 * 3600, 4500]), [None, None]);
    s.enter([7458, 26000], "BB", 3, 2);
    assert_eq!(s.ranks[0][0], Rank { value: 7458, name: "BB".into(), unit: 3, level: 2 });
    assert_eq!((s.ranks[1][0].name.as_str(), s.ranks[1][1].name.as_str(), s.ranks[1].len()), ("ZOOM", "BB", 16));
    s.fought([0, 1], Some(0));
    s.fought([0, 1], Some(0));
    s.fought([1, 0], None);
    assert_eq!(
        s.units[0],
        Unit { used: 3, beats: [0, 2], against: std::array::from_fn(|n| [[0; 3], [2, 0, 1]][usize::from(n == 1)]) }
    );
    assert_eq!(s.units[1].against[0], [0, 2, 1]);
    let old: Saved = serde_json::from_str(r#"{"time":100,"score":5,"count":2,"played":9}"#).unwrap();
    assert_eq!((old.time, old.ranks[0].len()), (100, 16));
}
