//! Galaxy kinds and their relative frequencies in hubble-hd.lua. The seven
//! spiral styles share one slot in the draw against other galaxy families.
mod forms;
pub(crate) mod light;
mod spiral;

use crate::{galaxy::Random, raster::Raster};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Grand,
    Pinwheel,
    Barred,
    Woolly,
    Golden,
    Ringed,
    Pale,
    Pair,
    Edge,
    Lenticular,
    Giant,
    Irregular,
    Sombrero,
    Ring,
    Cluster,
    Dwarf,
    Stripped,
}

use Kind::*;

pub const ALL: [Kind; 17] = [
    Grand, Pinwheel, Barred, Woolly, Golden, Ringed, Pale, Pair, Edge, Lenticular, Giant,
    Irregular, Sombrero, Ring, Cluster, Dwarf, Stripped,
];
const STYLE_ODDS: [u32; 7] = [27, 19, 17, 13, 11, 5, 8];
const SPIRALS: u32 = (1 << STYLE_ODDS.len()) - 1;
const FAMILY_SHIFT: usize = STYLE_ODDS.len() - 1;
const NAMES: [&str; 17] = [
    "grand",
    "pinwheel",
    "barred",
    "woolly",
    "golden",
    "ringed",
    "pale",
    "pair",
    "edge",
    "lenticular",
    "giant",
    "irregular",
    "sombrero",
    "ring",
    "cluster",
    "dwarf",
    "stripped",
];

impl Kind {
    /// Pairs and stripped disks have unbarred arms.
    pub fn plain(random: &mut Random) -> Self {
        match ALL[roll(random, SPIRALS, &STYLE_ODDS)] {
            Barred => Grand,
            other => other,
        }
    }

    pub fn spiral(self) -> bool {
        (1 << self as u32) & SPIRALS != 0
    }

    pub fn old(self) -> bool {
        matches!(self, Lenticular | Giant | Sombrero | Cluster)
    }

    pub fn tilt(self) -> f32 {
        match self {
            Lenticular => 0.3,
            Irregular => 0.6,
            Ring => 0.45,
            Dwarf => 0.7,
            _ if self.spiral() => 0.3,
            _ => 1.,
        }
    }

    pub fn spin(self) -> f32 {
        match self {
            Lenticular => 0.4,
            Irregular | Ring => 0.5,
            _ if self.spiral() => 1.,
            _ => 0.,
        }
    }

    pub fn paint(self, seed: u64, size: u32, relief: f32) -> Raster<3> {
        if self.spiral() {
            spiral::paint(self, seed, size, relief)
        } else {
            forms::paint(self, seed, size, relief)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Selection(u32);

impl Selection {
    pub fn parse(names: &str) -> Result<Self, String> {
        let mut mask = 0;
        let mut spirals = false;
        for name in names
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
        {
            if name == "spiral" {
                spirals = true;
            } else if let Some(i) = NAMES.iter().position(|&s| s == name) {
                mask |= 1 << i;
            } else {
                return Err(format!(
                    "unknown kind {name:?}. Choose spiral or {}",
                    NAMES.join(", ")
                ));
            }
        }
        if spirals && mask & SPIRALS == 0 {
            mask |= SPIRALS;
        }
        Ok(Self(mask))
    }

    pub fn pick(self, random: &mut Random, recent: &mut History) -> Kind {
        let mask = if self.0 == 0 {
            (1 << ALL.len()) - 1
        } else {
            self.0
        };
        let styles = mask & SPIRALS;
        // A named spiral subset has equal weights. Explicitly picking the family
        // keeps the relative frequencies of its seven styles.
        let mut families = mask & !SPIRALS;
        if families.count_ones() + u32::from(styles != 0) >= 4 {
            exclude(&mut families, &recent.families);
        }
        let choices = (families >> FAMILY_SHIFT) | u32::from(styles != 0);
        let family = roll(random, choices, &[46, 9, 8, 6, 6, 6, 4, 2, 4, 4, 3]);
        if family != 0 {
            let kind = ALL[family + FAMILY_SHIFT];
            recent.families = [Some(kind), recent.families[0]];
            return kind;
        }
        let mut allowed = styles;
        let skip = (styles.count_ones() as usize - 1).min(2);
        exclude(&mut allowed, &recent.styles[..skip]);
        let odds = if styles == SPIRALS {
            STYLE_ODDS
        } else {
            [1; 7]
        };
        let kind = ALL[roll(random, allowed, &odds)];
        recent.styles = [Some(kind), recent.styles[0]];
        kind
    }
}

fn roll(random: &mut Random, mask: u32, weights: &[u32]) -> usize {
    let choices = weights
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0);
    let total: u32 = choices.clone().map(|(_, n)| *n).sum();
    let mut rank = (random.unit() * total as f32) as u32;
    for (i, &weight) in choices {
        if rank < weight {
            return i;
        }
        rank -= weight;
    }
    unreachable!("nonempty draw")
}

fn exclude(mask: &mut u32, recent: &[Option<Kind>]) {
    for &kind in recent.iter().flatten() {
        *mask &= !(1 << kind as u32);
    }
}

#[derive(Default)]
pub struct History {
    styles: [Option<Kind>; 2],
    families: [Option<Kind>; 2],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_matches_the_gallery_and_lua_names() {
        let lua = include_str!("../../../../../hubble-hd.lua");
        let names: Vec<_> = lua
            .lines()
            .filter_map(|s| {
                s.strip_prefix("  { name = \"")?
                    .split_once("\", odds = ")
                    .map(|(n, _)| n)
            })
            .collect();
        assert_eq!(names.len(), ALL.len() + 1);
        let mut random = Random(3);
        for (i, name) in NAMES.iter().enumerate() {
            assert!(names.contains(name));
            let choice = Selection::parse(name).unwrap();
            assert_eq!(choice.pick(&mut random, &mut History::default()), ALL[i]);
        }
        assert!(Selection::parse("grand, misspelled").is_err());
        for (text, expected) in [
            ("", 17),
            ("spiral", 7),
            ("spiral, ring", 8),
            ("barred, pair, ring, pair", 3),
            ("spiral,grand", 1),
        ] {
            let mut history = History::default();
            let mut seen = 0u32;
            let allowed = Selection::parse(text).unwrap();
            for _ in 0..2000 {
                let kind = allowed.pick(&mut random, &mut history);
                seen |= 1 << kind as u32;
            }
            assert_eq!(seen.count_ones(), expected, "{text:?}");
        }
    }
}
