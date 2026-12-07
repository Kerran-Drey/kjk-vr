//! The Force powers a gesture can name in `vr.ini` (`gesture_*` keys), by
//! family: each family's tiers from the lowest up, by their `spells.2da`
//! rows (`rules::rows`), and the words that name them. A gesture names a
//! power by any of its words; it casts the highest tier of that family the
//! character can use, unless the name ends with `!` (or starts with
//! `exact`), which keeps it to the tier named.

/// A family's tiers: each tier's names (the first is how the game names
/// it) and its row, lowest first.
pub(super) struct Family {
    pub tiers: &'static [(&'static [&'static str], u16)],
}

pub(super) const FAMILIES: &[Family] = &[
    Family {
        tiers: &[
            (&["force push", "push"], 23),
            (&["force whirlwind", "whirlwind"], 27),
            (&["force wave", "wave"], 26),
        ],
    },
    Family {
        tiers: &[
            (&["shock"], 43),
            (&["force lightning", "lightning"], 35),
            (&["force storm", "storm"], 25),
        ],
    },
    Family {
        tiers: &[
            (&["stun"], 46),
            (&["stasis", "force stasis"], 29),
            (&["stasis field", "mass stasis"], 44),
        ],
    },
    Family {
        tiers: &[(&["cure"], 10), (&["heal"], 28), (&["master heal"], 134)],
    },
    Family {
        tiers: &[
            (&["burst of speed", "speed", "speed burst"], 8),
            (&["knight speed"], 34),
            (&["master speed", "speed mastery"], 37),
        ],
    },
    Family {
        tiers: &[
            (&["force aura", "aura"], 18),
            (&["force shield", "shield"], 24),
            (&["force armor", "force armour", "armor", "armour"], 17),
        ],
    },
    Family {
        tiers: &[
            (&["force valor", "valor", "valour"], 22),
            (&["knight valor"], 33),
            (&["master valor"], 36),
        ],
    },
    Family {
        tiers: &[
            (&["wound"], 50),
            (&["choke", "force choke"], 9),
            (&["kill", "force kill"], 32),
        ],
    },
    Family {
        tiers: &[(&["drain life", "drain"], 15), (&["death field"], 11)],
    },
    Family {
        tiers: &[(&["slow"], 45), (&["affliction"], 7), (&["plague"], 38)],
    },
    Family {
        tiers: &[(&["fear"], 16), (&["horror"], 30), (&["insanity"], 31)],
    },
    Family {
        tiers: &[(&["affect mind"], 6), (&["dominate mind", "dominate"], 14)],
    },
    Family {
        tiers: &[
            (&["stun droid", "droid stun"], 47),
            (&["disable droid", "droid disable"], 12),
            (&["destroy droid", "droid destroy"], 13),
        ],
    },
    Family {
        tiers: &[
            (&["force resistance", "resist force"], 41),
            (&["force immunity"], 20),
        ],
    },
    Family {
        tiers: &[
            (&["energy resistance", "resist energy"], 42),
            (&["improved energy resistance"], 40),
        ],
    },
    Family {
        tiers: &[
            (&["force suppression", "suppress force"], 48),
            (&["force breach", "breach"], 19),
        ],
    },
    Family {
        tiers: &[
            (&["throw lightsaber", "saber throw"], 49),
            (&["advanced throw lightsaber"], 4),
        ],
    },
    // KOTOR II's.
    Family {
        tiers: &[
            (&["drain force"], 153),
            (&["improved drain force"], 154),
            (&["master drain force"], 155),
        ],
    },
    Family {
        tiers: &[
            (&["force scream", "scream"], 159),
            (&["improved force scream"], 160),
            (&["master force scream"], 161),
        ],
    },
    Family {
        tiers: &[
            (&["fury"], 164),
            (&["improved fury"], 165),
            (&["master fury"], 166),
        ],
    },
    Family {
        tiers: &[
            (&["revitalize"], 173),
            (&["improved revitalize"], 174),
            (&["master revitalize"], 175),
        ],
    },
    Family {
        tiers: &[(&["force barrier", "barrier"], 135)],
    },
    Family {
        tiers: &[(&["force body"], 150)],
    },
    Family {
        tiers: &[(&["force crush", "crush"], 177)],
    },
    Family {
        tiers: &[(&["force sight", "sight"], 176)],
    },
    Family {
        tiers: &[(&["force repulsion", "repulsion"], 162)],
    },
    Family {
        tiers: &[(&["force redirection", "redirection"], 163)],
    },
    Family {
        tiers: &[(&["battle meditation"], 138)],
    },
    Family {
        tiers: &[(&["mind trick"], 181)],
    },
];

/// A power a gesture names: the rows it may cast, best first (the family's
/// highest tier down to the one named; the one named alone when exact).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub rows: Vec<u16>,
}

/// The family (`FAMILIES`' index) of the power `text` names, whatever
/// tier and however marked exact; `None` for nothing or an unknown word.
pub fn family_of(text: &str) -> Option<usize> {
    let words = text.trim().to_lowercase();
    let words = words.strip_suffix('!').unwrap_or(&words).trim();
    let words = words.strip_prefix("exact ").unwrap_or(words);
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    FAMILIES
        .iter()
        .position(|family| (family.tiers.iter()).any(|(names, _)| names.contains(&words.as_str())))
}

/// What `text` names (`None` for nothing, or a word no power has).
pub fn named(text: &str) -> Option<Named> {
    let mut words = text.trim().to_lowercase();
    let mut exact = false;
    if let Some(rest) = words.strip_suffix('!') {
        words = rest.trim().to_string();
        exact = true;
    }
    if let Some(rest) = words.strip_prefix("exact ") {
        words = rest.trim().to_string();
        exact = true;
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() || words == "none" {
        return None;
    }
    FAMILIES.iter().find_map(|family| {
        let at = family
            .tiers
            .iter()
            .position(|(names, _)| names.contains(&words.as_str()))?;
        let rows = if exact {
            vec![family.tiers[at].1]
        } else {
            // From the highest tier down: the best the character can use.
            family.tiers.iter().rev().map(|(_, row)| *row).collect()
        };
        Some(Named { rows })
    })
}

/// The names the file lists for the player to copy, each family on a line.
pub fn listed() -> Vec<String> {
    FAMILIES
        .iter()
        .map(|family| {
            family
                .tiers
                .iter()
                .map(|(names, _)| names[0])
                .collect::<Vec<_>>()
                .join(" > ")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_casts_its_familys_best_unless_exact() {
        assert_eq!(named("shock").unwrap().rows, vec![25, 35, 43]);
        assert_eq!(named("Force  Storm").unwrap().rows, vec![25, 35, 43]);
        assert_eq!(named("shock!").unwrap().rows, vec![43]);
        assert_eq!(named("exact force push").unwrap().rows, vec![23]);
        assert_eq!(named("burst of speed").unwrap().rows, vec![37, 34, 8]);
        assert_eq!(named("none"), None);
        assert_eq!(named("telekinesis"), None);
        assert!(listed()[0].starts_with("force push > force whirlwind"));
    }
}
