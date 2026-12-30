//! School lockouts, for `C_LossOfControl`. The server names none: a counter sends
//! `SMSG_SPELL_COOLDOWN` over the player's silenceable spells of the locked school, all for the
//! lockout's time, and the spell log's interrupt, which names the counter and the cast it cut.
//! Which of the two comes first is the server version's choice, so either waits for the other.

use std::time::{Duration, Instant};

use benilla_ui::script::UiScript;
use bevy::prelude::*;

use crate::ui_action::Spells;

/// `PreventionType` of a spell a silence, and so a lockout, stops.
const PREVENTION_SILENCE: u32 = 1;

/// How long a cooldown packet and its interrupt entry wait for each other.
const CONFIRM_WITHIN: Duration = Duration::from_secs(1);

/// A cooldown packet shaped as a lockout.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    duration_ms: u32,
    /// Each listed spell's school mask.
    schools: Vec<u32>,
}

impl Candidate {
    /// No flags, one time for every entry, and every spell one a silence stops.
    pub(crate) fn of(flags: u8, pairs: &[(u32, u32)], spells: Option<&Spells>) -> Option<Self> {
        let &(_, duration_ms) = pairs.first()?;
        if flags != 0 || duration_ms == 0 || pairs.iter().any(|&(_, ms)| ms != duration_ms) {
            return None;
        }
        let spells = spells?;
        let schools = pairs
            .iter()
            .map(|&(id, _)| {
                spells
                    .catalog
                    .get(id)
                    .filter(|d| d.prevention_type == PREVENTION_SILENCE)
                    .map(|d| d.school_mask)
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            duration_ms,
            schools,
        })
    }

    /// The lockout's seconds, when every listed spell shares a school with the cut cast.
    fn lasting(&self, school: u32) -> Option<f64> {
        self.schools
            .iter()
            .all(|&s| s & school != 0)
            .then(|| f64::from(self.duration_ms) * 0.001)
    }
}

/// The half that came first, until the other takes it.
#[derive(Resource)]
enum Waiting {
    Cooldowns(Candidate, Instant),
    Interrupt {
        spell_id: u32,
        school: u32,
        at: Instant,
    },
}

/// The player's latest cooldown packet: the lockout of the interrupt entry before it, or held for
/// the one after.
pub(crate) fn offer(world: &mut World, candidate: Option<Candidate>) {
    let Some(candidate) = candidate else {
        return;
    };
    if let Some(&Waiting::Interrupt {
        spell_id,
        school,
        at,
    }) = world.get_resource::<Waiting>()
    {
        if let Some(seconds) = candidate
            .lasting(school)
            .filter(|_| at.elapsed() < CONFIRM_WITHIN)
        {
            world.remove_resource::<Waiting>();
            lock(world, spell_id, school, seconds);
            return;
        }
    }
    world.insert_resource(Waiting::Cooldowns(candidate, Instant::now()));
}

/// `spell_id` interrupted our cast of `school`: the lockout the packet before it described, or
/// held for the packet after.
pub(crate) fn confirm(world: &mut World, spell_id: u32, school: u32) {
    if let Some(Waiting::Cooldowns(candidate, at)) = world.remove_resource::<Waiting>() {
        if let Some(seconds) = candidate
            .lasting(school)
            .filter(|_| at.elapsed() < CONFIRM_WITHIN)
        {
            lock(world, spell_id, school, seconds);
            return;
        }
    }
    world.insert_resource(Waiting::Interrupt {
        spell_id,
        school,
        at: Instant::now(),
    });
}

fn lock(world: &mut World, spell_id: u32, school: u32, seconds: f64) {
    if let Some(mut script) = world.get_non_send_resource_mut::<UiScript>() {
        script.add_school_lockout(spell_id, school, seconds);
    }
}

#[cfg(test)]
mod tests {
    use benilla_formats::{SpellCatalog, SpellDisplay};

    use super::*;

    fn spells() -> Spells {
        let spell = |school_mask, prevention_type| SpellDisplay {
            school_mask,
            prevention_type,
            ..Default::default()
        };
        Spells {
            // Fire, frost, frostfire and a physical ability.
            catalog: SpellCatalog::from_displays(
                [
                    (1, spell(4, 1)),
                    (2, spell(16, 1)),
                    (3, spell(20, 1)),
                    (4, spell(1, 2)),
                ]
                .into_iter()
                .collect(),
            ),
            ..Spells::empty_for_tests()
        }
    }

    #[test]
    fn a_lockout_is_one_time_over_silenceable_spells_of_the_school() {
        let s = spells();
        let of = |flags, pairs: &[(u32, u32)]| Candidate::of(flags, pairs, Some(&s));
        let fire = of(0, &[(1, 8000), (3, 8000)]).unwrap();
        assert_eq!(fire.lasting(4), Some(8.0));
        assert_eq!(fire.lasting(16), None);
        // A frostfire cast locks both schools.
        let both = of(0, &[(1, 4000), (2, 4000)]).unwrap();
        assert_eq!(both.lasting(20), Some(4.0));
        assert_eq!(of(1, &[(1, 8000)]), None);
        assert_eq!(of(0, &[(1, 8000), (2, 6000)]), None);
        assert_eq!(of(0, &[(1, 8000), (4, 8000)]), None);
        assert_eq!(of(0, &[(9, 8000)]), None);
        assert_eq!(of(0, &[]), None);
    }

    #[test]
    fn the_packet_and_the_entry_pair_in_either_order() {
        let s = spells();
        let fire = || Candidate::of(0, &[(1, 8000)], Some(&s));
        let mut world = World::new();
        offer(&mut world, fire());
        confirm(&mut world, 1766, 4);
        assert!(!world.contains_resource::<Waiting>(), "cooldowns first");
        confirm(&mut world, 1766, 4);
        offer(&mut world, None);
        offer(&mut world, fire());
        assert!(!world.contains_resource::<Waiting>(), "interrupt first");
        confirm(&mut world, 1766, 16);
        offer(&mut world, fire());
        assert!(
            matches!(world.get_resource(), Some(Waiting::Cooldowns(..))),
            "another school's packet is no match"
        );
    }
}
