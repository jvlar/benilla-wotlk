//! The effect rows behind an area spell, one line an effect: effect, aura, targets, radius, chain
//! and trigger. Reads `name id` lines from the file named, else the spell ids given.
fn main() -> anyhow::Result<()> {
    let data = benilla_formats::wow_data().expect("no WoW install found (set $WOW_DATA)");
    let mut chain = benilla_formats::open_chain(&data)?;
    let catalog = benilla_formats::load_spell_catalog(&mut chain)?;
    let radii = benilla_formats::load_spell_radii(&mut chain)?;
    let arg = std::env::args().nth(1).expect("a file or spell ids");
    let ids: Vec<(String, u32)> = match std::fs::read_to_string(&arg) {
        Ok(text) => text
            .lines()
            .filter_map(|l| {
                let (name, id) = l.rsplit_once(' ')?;
                Some((name.to_string(), id.trim().parse().ok()?))
            })
            .collect(),
        Err(_) => std::env::args()
            .skip(1)
            .filter_map(|a| Some((String::new(), a.parse().ok()?)))
            .collect(),
    };
    for (label, id) in ids {
        let Some(d) = catalog.get(id) else {
            println!("{label} {id}: no row");
            continue;
        };
        println!(
            "{label} {id} area {:?}",
            benilla_formats::spell_area(&catalog, &radii, id)
        );
        let rows: Vec<String> = (0..3)
            .filter(|&i| d.effects[i] != 0)
            .map(|i| {
                format!(
                    "e{} aura{} A{} B{} r{} trig{} chain{}",
                    d.effects[i],
                    d.effect_apply_aura[i],
                    d.effect_implicit_target_a[i],
                    d.effect_implicit_target_b[i],
                    radii
                        .get(d.effect_radius_index[i])
                        .map_or(0.0, |r| r.radius),
                    d.effect_trigger_spell[i],
                    d.effect_chain_targets[i],
                )
            })
            .collect();
        println!(
            "{label} {id} {} class{} types{:x} | {}",
            d.name,
            d.dmg_class,
            d.target_creature_type,
            rows.join(" | ")
        );
    }
    Ok(())
}
