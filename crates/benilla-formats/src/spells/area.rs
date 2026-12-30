//! Which enemies a spell's area takes, for `GetSpellArea` and `GetSpellEnemies`: its yards and what
//! they are measured from, off the effects' implicit targets and radii.

use super::{SpellCatalog, SpellDisplay, SpellRadiusCatalog};

/// What a [`SpellArea`] is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaCenter {
    Caster,
    /// The target, and a point on the ground, which is put under the target.
    Target,
    /// The caster's fire totem.
    FireTotem,
}

/// An area on enemies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpellArea {
    pub center: AreaCenter,
    pub yards: f32,
    /// The spell jumps from its target: the yards are between two units' edges.
    pub chain: bool,
    /// It does damage, where a shout or a fear does not.
    pub damages: bool,
    /// The spell whose effect the area is, a triggered one's for a spell that only triggers.
    pub spell: u32,
}

/// The spells whose area only the server's scripts reach: by rank, the cast and what it sets off.
const SCRIPTED: [(u32, u32); 19] = [
    // Seed of Corruption
    (27243, 27285),
    (47835, 47833),
    (47836, 47834),
    // Fire Nova
    (1535, 8349),
    (8498, 8502),
    (8499, 8503),
    (11314, 11306),
    (11315, 11307),
    (25546, 25535),
    (25547, 25537),
    (61649, 61650),
    (61657, 61654),
    // Explosive Trap, a game object
    (13813, 13812),
    (14316, 14314),
    (14317, 14315),
    (27025, 27026),
    (49066, 49064),
    (49067, 49065),
    // Living Bomb
    (55360, 55362),
];
const FIRE_NOVA: std::ops::RangeInclusive<usize> = 3..=11;
const TRAP: std::ops::RangeInclusive<usize> = 12..=17;

/// How far a chain jumps by `DmgClass`, as the server has it: 5 yd for a melee cleave, 7.5 for a
/// ranged one, 10 for a magic one.
fn jump(d: &SpellDisplay) -> f32 {
    match d.dmg_class {
        2 => 5.0,
        3 => 7.5,
        _ => 10.0,
    }
}

fn effect_area(
    d: &SpellDisplay,
    i: usize,
    radii: &SpellRadiusCatalog,
    id: u32,
) -> Option<SpellArea> {
    let (a, b) = (d.effect_implicit_target_a[i], d.effect_implicit_target_b[i]);
    let (effect, aura) = (d.effects[i], d.effect_apply_aura[i]);
    let damages = match effect {
        2 | 9 | 17 | 31 | 58 | 121 => true,
        // An aura: periodic damage, or for a ground effect the scripted tick of Death and Decay.
        6 => aura == 3,
        27 => matches!(aura, 3 | 226),
        _ => false,
    };
    // A dummy tick on the caster names an area it does not use.
    if effect == 0 || (effect == 6 && aura == 226) {
        return None;
    }
    if a == 6 && d.effect_chain_targets[i] > 1 {
        return Some(SpellArea {
            center: AreaCenter::Target,
            yards: jump(d),
            chain: true,
            damages,
            spell: id,
        });
    }
    let enemies = |t| matches!(t, 15 | 16 | 28);
    let cone = |t| matches!(t, 24 | 54 | 104);
    let center = if cone(a) || (matches!(a, 1 | 18 | 22) && enemies(b)) {
        AreaCenter::Caster
    } else if enemies(a) || enemies(b) {
        AreaCenter::Target
    } else {
        return None;
    };
    let yards = radii.get(d.effect_radius_index[i])?.radius;
    (yards > 0.0).then_some(SpellArea {
        center,
        yards,
        chain: false,
        damages,
        spell: id,
    })
}

/// The area `id` takes enemies in, its damaging one first; `None` for a spell without one.
pub fn spell_area(
    catalog: &SpellCatalog,
    radii: &SpellRadiusCatalog,
    id: u32,
) -> Option<SpellArea> {
    if let Some(at) = SCRIPTED.iter().position(|&(cast, _)| cast == id) {
        let area = walk(catalog, radii, SCRIPTED[at].1, 0)?;
        let center = if FIRE_NOVA.contains(&at) {
            AreaCenter::FireTotem
        } else if TRAP.contains(&at) {
            AreaCenter::Caster
        } else {
            AreaCenter::Target
        };
        return Some(SpellArea { center, ..area });
    }
    walk(catalog, radii, id, 0)
}

fn walk(
    catalog: &SpellCatalog,
    radii: &SpellRadiusCatalog,
    id: u32,
    depth: u32,
) -> Option<SpellArea> {
    let d = catalog.get(id)?;
    let own = || (0..3).filter_map(|i| effect_area(d, i, radii, id));
    if let Some(area) = own().find(|a| a.damages) {
        return Some(area);
    }
    // `SPELL_EFFECT_TRIGGER_SPELL`, `_TRIGGER_MISSILE` and the periodic trigger auras.
    let triggered = (0..3)
        .filter(|&i| {
            matches!(d.effects[i], 32 | 64)
                || (d.effects[i] == 6 && matches!(d.effect_apply_aura[i], 23 | 227))
        })
        .filter(|_| depth < 2)
        .filter_map(|i| walk(catalog, radii, d.effect_trigger_spell[i], depth + 1))
        .find(|a| a.damages);
    triggered.or_else(|| own().next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use AreaCenter::*;

    /// The areas of the shipped spells every class's rotation counts by.
    #[test]
    fn the_shipped_area_spells_read_their_yards_and_center() {
        let data = crate::wow_data_or_skip!();
        let mut chain = crate::open_chain(&data).expect("open chain");
        let catalog = crate::load_spell_catalog(&mut chain).expect("spells");
        let radii = crate::load_spell_radii(&mut chain).expect("radii");
        let area = |id| spell_area(&catalog, &radii, id).map(|a| (a.center, a.yards, a.damages));
        for (name, id, center, yards, damages) in [
            ("Divine Storm", 53385, Caster, 8.0, true),
            ("Consecration", 48819, Caster, 8.0, true),
            ("Holy Wrath", 48817, Caster, 10.0, true),
            ("Avenger's Shield", 48827, Target, 7.5, true),
            ("Whirlwind", 1680, Caster, 8.0, true),
            ("Bladestorm", 46924, Caster, 8.0, true),
            ("Shockwave", 46968, Caster, 10.0, true),
            ("Cleave", 47520, Target, 5.0, true),
            ("Demoralizing Shout", 47437, Caster, 10.0, false),
            ("Seed of Corruption", 47836, Target, 15.0, true),
            ("Rain of Fire", 47820, Target, 8.0, true),
            ("Shadowflame", 61290, Caster, 10.0, true),
            ("Mind Sear", 53023, Target, 10.0, true),
            ("Blizzard", 42940, Target, 8.0, true),
            ("Volley", 58434, Target, 8.0, true),
            ("Explosive Trap", 49067, Caster, 10.0, true),
            ("Multi-Shot", 49048, Target, 7.5, true),
            ("Fire Nova", 61657, FireTotem, 10.0, true),
            ("Chain Lightning", 49271, Target, 10.0, true),
            ("Hurricane", 48467, Target, 8.0, true),
            ("Swipe (Bear)", 48562, Caster, 8.0, true),
            ("Death and Decay", 49938, Target, 10.0, true),
            ("Blood Boil", 49941, Caster, 10.0, true),
            ("Howling Blast", 51411, Target, 10.0, true),
            ("Pestilence", 50842, Target, 10.0, false),
            ("Fan of Knives", 51723, Caster, 8.0, true),
        ] {
            assert_eq!(area(id), Some((center, yards, damages)), "{name}");
        }
        for (name, id) in [
            ("Crusader Strike", 35395),
            ("Shadow Bolt", 47809),
            ("Force of Nature", 33831),
            ("Battle Shout", 47436),
            ("Chain Heal", 55459),
        ] {
            assert_eq!(area(id), None, "{name}");
        }
    }
}
