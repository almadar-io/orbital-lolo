//! G-ORB-027: every config knob a trait declares is read somewhere in its
//! orbital — an effect, a guard, a render tree (a hoisted render child counts:
//! it is a sibling trait of the same orbital), or another knob's default. A
//! declared knob nothing reads is dead surface: a call site sets it and nothing
//! changes. Judged on the lowered orbital, before inline substitutes `@config.X`.
//! The reads come from `OrbitalKnobReads`, the one typed reader.

use orbital_core_base::schema::config_use::OrbitalKnobReads;
use orbital_core_base::schema::{Orbital, StepOwner, TraitReference};

use crate::error::LowerError;

pub(crate) fn check_orbital_config_knobs_read(orbital: &Orbital) -> Result<(), LowerError> {
    let reads = OrbitalKnobReads::of(orbital);
    let mut unread = Vec::new();
    for (index, trait_ref) in orbital.traits.iter().enumerate() {
        let TraitReference::Inline(def) = trait_ref else {
            continue;
        };
        let Some(config) = def.config.as_ref() else {
            continue;
        };
        for knob in config.keys() {
            // The kernel reads the step owner itself (EXEC-OWNER-1).
            if knob == StepOwner::KNOB {
                continue;
            }
            if !reads.is_read(index, knob) {
                unread.push(format!("{}.{}", def.name, knob));
            }
        }
    }
    unread.sort();
    if unread.is_empty() {
        Ok(())
    } else {
        Err(LowerError::ConfigKnobUnread { unread })
    }
}
