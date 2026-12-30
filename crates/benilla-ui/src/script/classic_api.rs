//! The WotLK Classic (3.4.x) addon API, for addons written against that client.
//!
//! Many globals keep their name between 3.3.5a and 3.4.x and change their returns (`GetSpellInfo`,
//! `UnitAura`, the combat log), so one global table cannot serve both. An addon whose
//! `## Interface` is 3.4.x runs in an environment of its own, `classic_api.lua`'s table over `_G`:
//! it reads the Classic answers there and everything else, and writes every new global, in `_G`.
//! The stock UI and 3.3.5a addons never see it.

use std::cell::Cell;

use mlua::{Function, Lua, MultiValue, Table, Value};

/// The registry key of the one environment every Classic addon of a VM shares.
const REG_ENV: &str = "benilla.classic_env";
/// The registry key of the Lua layer's `adopt(frame)`.
const REG_ADOPT: &str = "benilla.classic_adopt";

/// The `## Interface` numbers of the WotLK Classic client, 3.4.0 up to the next expansion's.
pub(crate) const CLASSIC_INTERFACES: std::ops::Range<u32> = 30400..40000;

thread_local! {
    /// The spell of the `UNIT_SPELLCAST_*` event now firing, 0 outside one: 3.3.5a passes the
    /// name and rank where 3.4.x passes the id.
    static EVENT_SPELL: Cell<u32> = const { Cell::new(0) };
    /// Whether the combat-log entry now firing is an off-hand one: 3.3.5a passes no such value.
    static EVENT_OFF_HAND: Cell<bool> = const { Cell::new(false) };
    /// Inside a call a Classic addon made through `classic_call`.
    static CALLING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the running verb answers a Classic addon, which may be told of `nameplateN`.
pub(crate) fn calling() -> bool {
    CALLING.get()
}

/// A school a counter locked, `start` in `GetTime` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SchoolLockout {
    /// The interrupting spell.
    spell_id: u32,
    school: u32,
    start: f64,
    duration: f64,
}

impl super::UiScript {
    /// Fire inside `f` with `spell_id` as the event's spell.
    pub fn with_event_spell<R>(&mut self, spell_id: u32, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = EVENT_SPELL.replace(spell_id);
        let out = f(self);
        EVENT_SPELL.set(outer);
        out
    }

    /// Fire inside `f` a combat-log entry that is `off_hand`'s or not.
    pub fn with_event_off_hand<R>(&mut self, off_hand: bool, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = EVENT_OFF_HAND.replace(off_hand);
        let out = f(self);
        EVENT_OFF_HAND.set(outer);
        out
    }

    /// Whether this VM was built by `ReloadUI`, `PLAYER_ENTERING_WORLD`'s second 3.4.x value.
    pub fn set_reloading_ui(&mut self, reloading: bool) {
        self.model_mut().reloading_ui = reloading;
    }

    /// `spell_id` locked `school` for `duration` seconds from now, replacing what it overlaps.
    pub fn add_school_lockout(&mut self, spell_id: u32, school: u32, duration: f64) {
        let start = super::clock::now(self.lua());
        let mut model = self.model_mut();
        model
            .school_lockouts
            .retain(|l| l.school & school == 0 && l.start + l.duration > start);
        model.school_lockouts.push(SchoolLockout {
            spell_id,
            school,
            start,
            duration,
        });
    }
}

/// Whether `addon` was written for the WotLK Classic client.
pub(crate) fn wants(lua: &Lua, addon: &str) -> bool {
    lua.app_data_ref::<super::ModelCell>()
        .expect("model app_data")
        .addons
        .iter()
        .any(|a| a.name.eq_ignore_ascii_case(addon) && CLASSIC_INTERFACES.contains(&a.interface))
}

/// `chunk` in the Classic environment when `addon` asks for it, else as it is.
pub(crate) fn seat<'a>(
    lua: &Lua,
    chunk: mlua::Chunk<'a>,
    addon: &str,
) -> mlua::Result<mlua::Chunk<'a>> {
    if !wants(lua, addon) {
        return Ok(chunk);
    }
    Ok(chunk.set_environment(environment(lua)?))
}

/// The Lua layer. A debug build reads it from `BENILLA_CLASSIC_API` when set, so an edit to it
/// needs no rebuild.
fn source() -> String {
    #[cfg(debug_assertions)]
    if let Some(text) =
        std::env::var_os("BENILLA_CLASSIC_API").and_then(|p| std::fs::read_to_string(p).ok())
    {
        return text;
    }
    include_str!("classic_api.lua").into()
}

/// The dropdown and slider half of the layer, read as [`source`] is, from
/// `BENILLA_CLASSIC_MENU`.
fn menu_source() -> String {
    #[cfg(debug_assertions)]
    if let Some(text) =
        std::env::var_os("BENILLA_CLASSIC_MENU").and_then(|p| std::fs::read_to_string(p).ok())
    {
        return text;
    }
    include_str!("classic_menu.lua").into()
}

/// The GUID a 3.3.5a "0x…" string names.
fn raw_guid(guid: &str) -> Option<u64> {
    u64::from_str_radix(guid.strip_prefix("0x")?, 16).ok()
}

/// `found` as its GUIDs and how many stand still, or nothing.
fn near_enemies(
    lua: &Lua,
    found: Option<Vec<super::NearEnemy>>,
) -> mlua::Result<(Option<Table>, Option<usize>)> {
    let Some(found) = found else {
        return Ok((None, None));
    };
    let still = found.iter().filter(|e| !e.moving).count();
    let guids = lua.create_sequence_from(found.iter().map(|e| format!("0x{:016X}", e.guid)))?;
    Ok((Some(guids), Some(still)))
}

/// Register the 3.4.3 templates 3.3.5a does not ship.
fn register_templates(lua: &Lua) -> mlua::Result<()> {
    let doc = crate::framexml::parse(include_str!("classic_menu.xml"))
        .map_err(|e| mlua::Error::runtime(format!("classic_menu.xml: {e}")))?;
    let model = lua
        .app_data_ref::<super::ModelCell>()
        .expect("model app_data");
    for item in doc.items {
        if let crate::framexml::TopLevel::Template(mut el) = item {
            let Some(name) = el.name().map(str::to_string) else {
                continue;
            };
            el.mark_classic();
            model.framexml_templates.borrow_mut().insert(name, el);
        }
    }
    model.framexml_expanded_cache.borrow_mut().clear();
    Ok(())
}

/// Give `frame` the Classic side the layer's `CreateFrame` gives its frames, and answer the
/// environment.
pub(crate) fn adopt(lua: &Lua, frame: &Table) -> mlua::Result<Table> {
    let env = environment(lua)?;
    lua.named_registry_value::<mlua::Function>(REG_ADOPT)?
        .call::<()>(frame)?;
    Ok(env)
}

/// The VM's Classic environment, built on first use.
pub(crate) fn environment(lua: &Lua) -> mlua::Result<Table> {
    if let Some(env) = lua.named_registry_value::<Option<Table>>(REG_ENV)? {
        return Ok(env);
    }
    crate::script::model_mut_of(lua).nameplates.classic = true;
    let env: Table = lua
        .load(source())
        .set_name("=classic_api")
        .set_mode(mlua::ChunkMode::Text)
        .call(natives(lua)?)?;
    lua.load(menu_source())
        .set_name("=classic_menu")
        .set_mode(mlua::ChunkMode::Text)
        .set_environment(env.clone())
        .call::<()>(env.clone())?;
    register_templates(lua)?;
    lua.set_named_registry_value(REG_ENV, env.clone())?;
    Ok(env)
}

/// The spell a Classic argument names: a lone number is a spell id, whatever its size; a slot and
/// its book, or a name, resolve as 3.3.5a does.
fn spell(lua: &Lua, args: &MultiValue, verb: &str) -> mlua::Result<Option<(u32, bool)>> {
    if let Some(id) = args
        .front()
        .filter(|_| args.get(1).is_none_or(Value::is_nil))
        .and_then(|v| lua.coerce_number(v.clone()).ok().flatten())
    {
        return Ok(Some((super::binding_abi::ftol(id) as u32, false)));
    }
    super::spell_info::spell_of(lua, args, verb)
}

/// What the Lua layer cannot read through a 3.3.5a verb.
fn natives(lua: &Lua) -> mlua::Result<Table> {
    let n = lua.create_table()?;
    // adopter(adopt): the layer hands over what its `CreateFrame` does to a new frame.
    n.set(
        "adopter",
        lua.create_function(|lua, adopt: mlua::Function| {
            lua.set_named_registry_value(REG_ADOPT, adopt)
        })?,
    )?;
    // spell(id | name[, rank] | slot, book) → id, isPet.
    n.set(
        "spell",
        lua.create_function(|lua, args: MultiValue| {
            Ok(match spell(lua, &args, "GetSpellInfo")? {
                Some((id, pet)) => (Some(id), pet),
                None => (None, false),
            })
        })?,
    )?;
    // event_spell() → the spell of the UNIT_SPELLCAST_* event now firing, or nil.
    n.set(
        "event_spell",
        lua.create_function(|_, ()| Ok(Some(EVENT_SPELL.get()).filter(|&id| id != 0)))?,
    )?;
    // event_off_hand() → whether the combat-log entry now firing is an off-hand one.
    n.set(
        "event_off_hand",
        lua.create_function(|_, ()| Ok(EVENT_OFF_HAND.get()))?,
    )?;
    // reloading() → whether `ReloadUI` built this VM.
    n.set(
        "reloading",
        lua.create_function(|lua, ()| {
            Ok(lua
                .app_data_ref::<super::ModelCell>()
                .expect("model app_data")
                .reloading_ui)
        })?,
    )?;
    // control(id) → the loss-of-control type the spell's aura causes, or nil.
    n.set(
        "control",
        lua.create_function(|lua, id: u32| {
            Ok(super::spell_info::with_spell_source(lua, |s| s.spell_control(id)).flatten())
        })?,
    )?;
    // lockouts() → {spell, school, start, duration} of each school lockout, run out or not.
    n.set(
        "lockouts",
        lua.create_function(|lua, ()| {
            let held = lua
                .app_data_ref::<super::ModelCell>()
                .expect("model app_data")
                .school_lockouts
                .clone();
            let out = lua.create_table()?;
            for l in held {
                let row = lua.create_table()?;
                row.set("spell", l.spell_id)?;
                row.set("school", l.school)?;
                row.set("start", l.start)?;
                row.set("duration", l.duration)?;
                out.push(row)?;
            }
            Ok(out)
        })?,
    )?;
    // cast_spell(unit, channel) → the spell the unit casts or channels.
    n.set(
        "cast_spell",
        lua.create_function(|lua, (unit, channel): (String, bool)| {
            let guid = lua
                .app_data_ref::<super::ModelCell>()
                .expect("model app_data")
                .resolve_token(&unit)
                .ok()
                .flatten();
            Ok(guid
                .and_then(|g| super::world_loan::read_unit_cast(g, channel).flatten())
                .map(|c| c.spell_id)
                .filter(|&id| id != 0))
        })?,
    )?;
    // known(id) → the known-spell bits, hidden passives and talents included.
    n.set(
        "known",
        lua.create_function(|_, id: u32| {
            Ok(super::live::read_live(|l| l.spell_known(id)).unwrap_or(false))
        })?,
    )?;
    n.set(
        "talent_spell",
        lua.create_function(|lua, (talent, rank): (u32, i32)| {
            Ok(
                super::spell_info::with_spell_source(lua, |s| s.talent_rank_spell(talent, rank))
                    .flatten()
                    .map(|(id, _)| id),
            )
        })?,
    )?;
    n.set(
        "usable",
        lua.create_function(|lua, (id, pet): (u32, bool)| {
            Ok(
                super::spell_info::with_spell_source(lua, |s| s.spell_usable(id, pet))
                    .flatten()
                    .unwrap_or_default(),
            )
        })?,
    )?;
    n.set(
        "current",
        lua.create_function(|lua, id: u32| {
            Ok(super::spell_info::with_spell_source(lua, |s| s.is_current_spell(id)) == Some(true))
        })?,
    )?;
    n.set(
        "has_range",
        lua.create_function(|lua, (id, pet): (u32, bool)| {
            Ok(
                super::spell_info::with_spell_source(lua, |s| s.spell_has_range(id, pet))
                    == Some(true),
            )
        })?,
    )?;
    n.set(
        "in_range",
        lua.create_function(|lua, (id, pet, unit): (u32, bool, Value)| {
            let near = super::spell_info::range_unit(lua, &unit)
                .and_then(|guid| {
                    super::spell_info::with_spell_source(lua, |s| s.spell_in_range(id, pet, guid))
                })
                .flatten();
            Ok(super::spell_info::range_answer(near))
        })?,
    )?;
    n.set(
        "base_cooldown",
        lua.create_function(|lua, id: u32| {
            Ok(
                match super::spell_info::with_spell_source(lua, |s| s.spell_base_cooldown(id))
                    .flatten()
                {
                    Some((cd, gcd)) => (Some(cd), Some(gcd)),
                    None => (None, None),
                },
            )
        })?,
    )?;
    n.set(
        "item_spell",
        lua.create_function(|lua, item: Value| super::item_search::item_range_spell(lua, &item))?,
    )?;
    // item_delay(item) → a weapon's own swing time in seconds, nil for no weapon.
    n.set(
        "item_delay",
        lua.create_function(|lua, id: u32| {
            let model = lua
                .app_data_ref::<super::ModelCell>()
                .expect("model app_data");
            Ok(super::item_stats::item_record(&model, id)
                .map(|t| f64::from(t.delay_ms) / 1000.0)
                .filter(|&s| s > 0.0))
        })?,
    )?;
    // entry(guid) → the creature id of the held unit a "0x…" GUID names.
    n.set(
        "entry",
        lua.create_function(|_, guid: String| {
            Ok(guid
                .strip_prefix("0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
                .and_then(|g| super::live::read_live(|l| l.unit_entry(g)).flatten()))
        })?,
    )?;
    // enemies(guid, yards) → the GUIDs around the held unit `guid`, nearest first, and how many of
    // them stand still; nothing where it is not held.
    n.set(
        "enemies",
        lua.create_function(|lua, (guid, yards): (String, f32)| {
            near_enemies(
                lua,
                raw_guid(&guid)
                    .and_then(|g| super::live::read_live(|l| l.enemies_near(g, yards)).flatten()),
            )
        })?,
    )?;
    // spell_enemies(id[, target guid]) → the same for what our spell would take.
    n.set(
        "spell_enemies",
        lua.create_function(|lua, (id, target): (u32, Option<String>)| {
            let target = target.as_deref().and_then(raw_guid);
            near_enemies(
                lua,
                super::live::read_live(|l| l.spell_enemies(id, target)).flatten(),
            )
        })?,
    )?;
    // spell_area(id) → yards, "player"/"target"/"totem", whether it does damage.
    n.set(
        "spell_area",
        lua.create_function(|_, id: u32| {
            Ok(
                match super::live::read_live(|l| l.spell_area(id)).flatten() {
                    Some(a) => (Some(a.yards), Some(a.center), Some(a.damages)),
                    None => (None, None, None),
                },
            )
        })?,
    )?;
    n.set(
        "form_spell",
        lua.create_function(|lua, i: usize| {
            Ok(i.checked_sub(1).and_then(|i| {
                super::shapeshift::forms(lua)
                    .get(i)
                    .map(|f| f.view.spell_id)
            }))
        })?,
    )?;
    // cooldown(frame) → a Cooldown widget's start and duration in ms.
    n.set(
        "cooldown",
        lua.create_function(|lua, frame: Table| super::cooldown_widget::times(lua, &frame))?,
    )?;
    // file_id(path) → the FileDataID, or nil.
    n.set(
        "file_id",
        lua.create_function(|_, path: String| Ok(super::file_ids::id(&path)))?,
    )?;
    // file_path(id) → the path, or nil.
    n.set(
        "file_path",
        lua.create_function(|_, id: u32| Ok(super::file_ids::path(id)))?,
    )?;
    nameplate_natives(lua, &n)?;
    Ok(n)
}

/// What the layer's `C_NamePlate` reads, and the marks that keep `nameplateN` to Classic addons.
fn nameplate_natives(lua: &Lua, n: &Table) -> mlua::Result<()> {
    // classic_frame(frame): a frame a Classic addon made, which hears the plate events.
    n.set(
        "classic_frame",
        lua.create_function(|lua, frame: Table| {
            let handle = super::object::frame_handle_of(lua, &frame)?;
            let mut model = crate::script::model_mut_of(lua);
            model.nameplates.classic_frames.insert(handle, ());
            Ok(())
        })?,
    )?;
    // classic_call(verb, ...) → the verb's returns, its unit tokens including `nameplateN`.
    n.set(
        "classic_call",
        lua.create_function(|_, (verb, args): (Function, MultiValue)| {
            let outer = CALLING.replace(true);
            let out = verb.call::<MultiValue>(args);
            CALLING.set(outer);
            out
        })?,
    )?;
    n.set(
        "plates",
        lua.create_function(|lua, ()| {
            let ids: Vec<u32> = {
                let mut model = crate::script::model_mut_of(lua);
                let frames = model.nameplates.added_frames();
                frames.into_iter().map(|h| model.frame_id(h)).collect()
            };
            ids.into_iter()
                .map(|id| super::object::frame_wrapper(lua, id))
                .collect::<mlua::Result<Vec<_>>>()
        })?,
    )?;
    // plate(unit) → the plate frame of the unit `unit` names, or nil.
    n.set(
        "plate",
        lua.create_function(|lua, unit: String| {
            let id = {
                let mut model = crate::script::model_mut_of(lua);
                let guid = model.resolve_token(&unit).ok().flatten();
                let frame = guid.and_then(|g| model.nameplates.added_frame(g));
                frame.map(|h| model.frame_id(h))
            };
            id.map(|id| super::object::frame_wrapper(lua, id))
                .transpose()
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
