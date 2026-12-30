use std::rc::Rc;

use mlua::Table;

use crate::framexml;
use crate::loader::load_in_addon;
use crate::script::combat_log::{
    CombatLogEntry, CombatLogEvent, CombatLogInfo, CombatLogSpell, CombatLogUnit, Damage, Miss,
    MissType,
};
use crate::script::live::TestView;
use crate::script::tests::nameplate::{geometry, plate, walk_of};
use crate::script::{
    AddOnInfo, AuraState, PlateState, ScriptValue, SpellInfo, SpellInfoSource, UiScript, UnitCast,
    UnitGuids, UnitState,
};

/// "0x0000000000000010", a player.
const ME: u64 = 0x10;
/// Creature 36620, spawn 0x123.
const MOB: u64 = 0xF130_008F_0C00_0123;
/// Vehicle 33109, spawn 0xABC.
const VEHICLE: u64 = 0xF150_0081_5500_0ABC;

/// The FrameXML globals the layer reads that a bare VM lacks, and the tests' own helper.
const STUBS: &str = r##"
    UIParent = CreateFrame("Frame", "UIParent")
    GameTooltip = CreateFrame("GameTooltip", "GameTooltip")
    RAID_CLASS_COLORS = {
        MAGE = { r = 0.25, g = 0.78, b = 0.92 },
        WARRIOR = { r = 0.78, g = 0.61, b = 0.43 },
    }
    LOCALIZED_CLASS_NAMES_MALE = { MAGE = "Mage", WARRIOR = "Warrior" }
    BOOKTYPE_SPELL = "spell"
    LibStub = { marker = "stock" }
    -- Every value as text, nils and the count kept.
    function Join(...)
        local out = {}
        for i = 1, select("#", ...) do out[i] = tostring((select(i, ...))) end
        return table.concat(out, "|")
    end
"##;

struct Fixed;

impl SpellInfoSource for Fixed {
    fn spell_info(&self, spell_id: u32, _pet: bool) -> Option<SpellInfo> {
        (spell_id == 133).then(|| SpellInfo {
            name: "Fireball".into(),
            rank: "Rank 1".into(),
            texture: Some("Interface\\Icons\\Spell_Fire_FlameBolt".into()),
            cost: 30,
            power_type: 0,
            cast_ms: 1500,
            range: Some((0.0, 35.0)),
            ..Default::default()
        })
    }
}

fn addon(name: &str, interface: u32) -> AddOnInfo {
    AddOnInfo {
        name: name.into(),
        interface,
        enabled: true,
        ..Default::default()
    }
}

/// A VM with a 3.4.3 addon `Classic`, a 3.3.5a addon `Old`, and us, a creature and a vehicle.
fn script() -> UiScript {
    let mut s = UiScript::new().unwrap();
    s.set_unit_guids(&UnitGuids {
        player: ME,
        target: MOB,
        pet: VEHICLE,
        ..Default::default()
    });
    s.register_addons(
        vec![addon("Classic", 30403), addon("Old", 30300)],
        None,
        None,
        None,
    );
    s.set_spell_info_source(Rc::new(Fixed));
    s.run(STUBS).unwrap();
    s
}

fn run_as(s: &UiScript, addon: &str, chunk: &str) {
    let table: Table = s.lua().create_table().unwrap();
    s.run_chunk_named_with_addon(
        chunk.as_bytes(),
        &format!("@Interface\\AddOns\\{addon}\\main.lua"),
        addon,
        &table,
    )
    .unwrap();
    no_errors(s);
}

fn classic(s: &UiScript, chunk: &str) {
    run_as(s, "Classic", chunk);
}

fn old(s: &UiScript, chunk: &str) {
    run_as(s, "Old", chunk);
}

fn text(s: &UiScript, expr: &str) -> String {
    s.eval::<String>(&format!("return {expr}")).unwrap()
}

fn no_errors(s: &UiScript) {
    assert!(s.errors().is_empty(), "{:?}", s.errors());
}

// ── The environment ─────────────────────────────────────────────────────────────────────────

#[test]
fn only_a_classic_interface_gets_the_environment() {
    let s = script();
    classic(
        &s,
        "C_Build, C_Timer_Type = select(4, GetBuildInfo()), type(C_Timer)",
    );
    assert_eq!(s.eval::<i64>("return C_Build").unwrap(), 30403);
    assert_eq!(text(&s, "C_Timer_Type"), "table");

    old(
        &s,
        "O_Build, O_Timer_Type = select(4, GetBuildInfo()), type(C_Timer)",
    );
    assert_ne!(s.eval::<i64>("return O_Build").unwrap(), 30403);
    assert_eq!(text(&s, "O_Timer_Type"), "nil");
    assert_eq!(text(&s, "type(C_Timer)"), "nil", "the real _G is untouched");
}

#[test]
fn the_interface_range_is_3_4_x_and_later_wotlk_classic() {
    let mut s = script();
    s.register_addons(
        vec![
            addon("Below", 30399),
            addon("First", 30400),
            addon("Cata", 40000),
        ],
        None,
        None,
        None,
    );
    for (name, wants) in [("Below", false), ("First", true), ("Cata", false)] {
        assert_eq!(super::wants(s.lua(), name), wants, "{name}");
    }
    assert!(super::wants(s.lua(), "fIRST"), "names compare without case");
    assert!(!super::wants(s.lua(), "Unregistered"));
}

#[test]
fn get_spell_info_keeps_3_3_5a_shape_outside_the_classic_addon() {
    let s = script();
    classic(&s, "C_Info = Join(GetSpellInfo(133))");
    let stock = r"Fireball|Rank 1|Interface\Icons\Spell_Fire_FlameBolt|30|false|0|1500|0|35";
    assert_eq!(text(&s, "Join(GetSpellInfo(133))"), stock);
    old(&s, "O_Info = Join(GetSpellInfo(133))");
    assert_eq!(text(&s, "O_Info"), stock);
    assert_eq!(
        text(&s, "C_Info"),
        r"Fireball|nil|Interface\Icons\Spell_Fire_FlameBolt|1500|0|35|133|Interface\Icons\Spell_Fire_FlameBolt"
    );
}

#[test]
fn a_new_global_of_a_classic_addon_lands_in_the_real_globals() {
    let s = script();
    classic(
        &s,
        "Shared = 1; _G.Dotted = 2; _G['Indexed'] = 3; function ClassicFunc() return 4 end",
    );
    assert_eq!(
        text(&s, "Join(Shared, Dotted, Indexed, ClassicFunc())"),
        "1|2|3|4"
    );
    old(&s, "Seen = Shared");
    assert_eq!(s.eval::<i64>("return Seen").unwrap(), 1);
    // And the reverse read.
    old(&s, "FromOld = 'old'");
    classic(&s, "ReadBack = _G.FromOld .. getglobal('FromOld')");
    assert_eq!(text(&s, "ReadBack"), "oldold");
}

/// In the real client `_G` is the globals table, so `rawget` finds any global through it.
#[test]
fn rawget_on_the_classic_globals_finds_a_global() {
    let s = script();
    s.run("Existing = 'x'").unwrap();
    classic(
        &s,
        "Mine = 'y'; Got = Join(rawget(_G, 'Existing'), rawget(_G, 'Mine'))",
    );
    assert_eq!(text(&s, "Got"), "x|y");
}

#[test]
fn the_classic_lib_stub_leaves_the_stock_one_alone() {
    let s = script();
    classic(
        &s,
        "local lib = LibStub:NewLibrary('Test-1.0', 5); lib.v = 'classic'
         C_Lib = LibStub('Test-1.0').v; C_Marker = tostring(LibStub.marker)",
    );
    assert_eq!(text(&s, "C_Lib .. ' ' .. C_Marker"), "classic nil");
    assert_eq!(text(&s, "LibStub.marker"), "stock");
    assert!(s.eval::<bool>("return LibStub.libs == nil").unwrap());
    old(&s, "O_Marker = LibStub.marker");
    assert_eq!(text(&s, "O_Marker"), "stock");
}

#[test]
fn loadstring_in_a_classic_addon_compiles_into_the_classic_world() {
    let s = script();
    classic(
        &s,
        "Built = loadstring('return select(4, GetBuildInfo())')()",
    );
    assert_eq!(s.eval::<i64>("return Built").unwrap(), 30403);
}

// ── The XML loader ──────────────────────────────────────────────────────────────────────────

fn load_xml(s: &UiScript, addon: &str, xml: &str, files: &[(&str, &str)]) {
    let provider = |req: &str| -> Option<Vec<u8>> {
        files
            .iter()
            .find(|(name, _)| req.ends_with(name))
            .map(|(_, body)| body.as_bytes().to_vec())
    };
    let table = s.lua().create_table().unwrap();
    let doc = framexml::parse(xml).unwrap();
    let report = load_in_addon(
        s,
        &doc,
        &format!("Interface/AddOns/{addon}/{addon}.xml"),
        &provider,
        addon,
        &table,
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    no_errors(s);
}

const XML: &str = r#"<Ui>
    <Script file="a.lua"/>
    <Script>InlineBuild = select(4, GetBuildInfo())</Script>
    <Frame name="XmlFrame">
        <Scripts>
            <OnLoad>LoadBuild = select(4, GetBuildInfo())</OnLoad>
            <OnEvent>EventBuild = select(4, GetBuildInfo())</OnEvent>
        </Scripts>
    </Frame>
</Ui>"#;

#[test]
fn xml_script_files_and_inline_handlers_follow_the_addon_interface() {
    let s = script();
    let files = [("a.lua", "FileBuild = select(4, GetBuildInfo())")];
    let read = "Join(FileBuild, InlineBuild, LoadBuild, EventBuild)";
    let fire = |name: &str| format!("{name}:GetScript('OnEvent')({name}, 'X')");

    load_xml(&s, "Classic", XML, &files);
    s.run(&fire("XmlFrame")).unwrap();
    assert_eq!(text(&s, read), "30403|30403|30403|30403");

    // The same handler bodies for a 3.3.5a addon must not reuse the Classic compile.
    let stock: i64 = s.eval("return select(4, GetBuildInfo())").unwrap();
    // A frame name of its own, as a taken global keeps the first frame.
    load_xml(&s, "Old", &XML.replace("XmlFrame", "OldFrame"), &files);
    s.run(&fire("OldFrame")).unwrap();
    assert_eq!(text(&s, read), format!("{stock}|{stock}|{stock}|{stock}"));
}

/// A frame declared in a Classic addon's XML is as much a 3.4.x frame as a `CreateFrame` one: its
/// `RegisterEvent` takes a 3.4.x name and its handler reads 3.4.x arguments.
#[test]
fn an_xml_frame_of_a_classic_addon_receives_classic_events() {
    let mut s = script();
    load_xml(
        &s,
        "Classic",
        r#"<Ui><Frame name="XmlEvents"><Scripts>
            <OnLoad>self:RegisterEvent("UNIT_POWER_UPDATE")</OnLoad>
            <OnEvent>Got = Join(event, ...)</OnEvent>
        </Scripts></Frame></Ui>"#,
        &[],
    );
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    no_errors(&s);
    assert_eq!(text(&s, "tostring(Got)"), "UNIT_POWER_UPDATE|player|MANA");
}

/// The same for a handler set from Lua on an XML-declared frame.
#[test]
fn set_script_on_an_xml_frame_receives_classic_events() {
    let mut s = script();
    load_xml(&s, "Classic", r#"<Ui><Frame name="XmlBare"/></Ui>"#, &[]);
    classic(
        &s,
        "XmlBare:RegisterEvent('UNIT_POWER_UPDATE')
         XmlBare:SetScript('OnEvent', function(_, ...) Got = Join(...) end)",
    );
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    no_errors(&s);
    assert_eq!(text(&s, "tostring(Got)"), "UNIT_POWER_UPDATE|player|MANA");
}

// ── Return order ────────────────────────────────────────────────────────────────────────────

#[test]
fn unit_aura_and_unit_buff_answer_the_classic_fifteen() {
    let mut s = script();
    s.set_unit(
        "player",
        Some(UnitState {
            exists: true,
            has_object: true,
            player_controlled: true,
            ..Default::default()
        }),
    );
    let aura = |id: u32, helpful: bool| AuraState {
        spell_id: id,
        name: Some(format!("Aura{id}")),
        icon: Some("Icon".into()),
        count: 2,
        debuff_type: Some("Magic".into()),
        duration: 30.0,
        expiration_time: 130.0,
        helpful,
        caster: ME,
        ..Default::default()
    };
    s.set_player_auras(vec![aura(1243, true), aura(589, false)]);
    classic(
        &s,
        "A = Join(UnitAura('player', 1)); B = Join(UnitBuff('player', 1))
         D = Join(UnitDebuff('player', 1)); N = select('#', UnitAura('player', 2))",
    );
    let buff = "Aura1243|Icon|2|Magic|30|130|player|false|false|1243|false|false|true|false|1";
    assert_eq!(text(&s, "A"), buff);
    assert_eq!(text(&s, "B"), buff);
    assert_eq!(
        text(&s, "D"),
        "Aura589|Icon|2|Magic|30|130|player|false|false|589|false|false|true|false|1"
    );
    assert_eq!(s.eval::<i64>("return N").unwrap(), 0);
    // 3.3.5a's own shape still stands.
    assert_eq!(s.arity("UnitAura('player', 1)").unwrap(), 11);
}

#[test]
fn unit_class_adds_the_class_id() {
    let mut s = script();
    s.set_unit(
        "target",
        Some(UnitState {
            exists: true,
            has_object: true,
            class: Some("Mage".into()),
            class_file: Some("MAGE".into()),
            ..Default::default()
        }),
    );
    classic(
        &s,
        "C = Join(UnitClass('target')); B = Join(UnitClassBase('target'))
         I = Join(GetClassInfo(8))",
    );
    assert_eq!(text(&s, "C"), "Mage|MAGE|8");
    assert_eq!(text(&s, "B"), "MAGE|8");
    assert_eq!(text(&s, "I"), "Mage|MAGE|8");
    assert_eq!(s.arity("UnitClass('target')").unwrap(), 2);
}

fn heal() -> UnitCast {
    UnitCast {
        spell_id: 2050,
        name: "Lesser Heal".into(),
        rank: "Rank 1".into(),
        text: "Healing".into(),
        texture: Some("Icon".into()),
        start_ms: 10_000.0,
        end_ms: 11_500.0,
        cast_count: 7,
        ..Default::default()
    }
}

#[test]
fn casting_and_channel_info_answer_the_classic_order() {
    let mut s = script();
    s.set_now(10.0);
    let mut view = TestView {
        unit_casts: [((ME, false), heal()), ((MOB, true), heal())]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    crate::script::live::lending(&mut view, || {
        classic(
            &s,
            "Cast = Join(UnitCastingInfo('player')); Own = Join(CastingInfo())
             Chan = Join(UnitChannelInfo('target')); None = select('#', UnitCastingInfo('target'))",
        );
    });
    let cast = "Lesser Heal|Healing|Icon|10000|11500|false|Cast-3-0-0-0-2050-0000000007|false|2050";
    assert_eq!(text(&s, "Cast"), cast);
    assert_eq!(text(&s, "Own"), cast);
    assert_eq!(
        text(&s, "Chan"),
        "Lesser Heal|Healing|Icon|10000|11500|false|false|2050"
    );
    assert_eq!(s.eval::<i64>("return None").unwrap(), 0);
}

// ── GUIDs ───────────────────────────────────────────────────────────────────────────────────

#[test]
fn unit_guid_reads_as_the_classic_string() {
    let s = script();
    classic(
        &s,
        "P = UnitGUID('player'); C = UnitGUID('target'); V = UnitGUID('pet')
         Nobody = tostring(UnitGUID('party1'))",
    );
    assert_eq!(text(&s, "P"), "Player-1-00000010");
    assert_eq!(text(&s, "C"), "Creature-0-0-0-0-36620-0000000123");
    assert_eq!(text(&s, "V"), "Vehicle-0-0-0-0-33109-0000000ABC");
    assert_eq!(text(&s, "Nobody"), "nil");
    assert_eq!(text(&s, "UnitGUID('player')"), "0x0000000000000010");
}

// ── The combat log ──────────────────────────────────────────────────────────────────────────

/// Us, marked with the star.
fn source() -> CombatLogUnit {
    CombatLogUnit {
        guid: ME,
        name: Some("Claude".into()),
        flags: 0x511 | 0x0010_0000,
    }
}

/// The creature, marked with the skull.
fn dest() -> CombatLogUnit {
    CombatLogUnit {
        guid: MOB,
        name: Some("Kobold".into()),
        flags: 0xa48 | 0x0800_0000,
    }
}

fn entry(event: CombatLogEvent, spell: bool, info: CombatLogInfo) -> CombatLogEntry {
    CombatLogEntry {
        time_ms: 0,
        timestamp: 100.5,
        event,
        source: source(),
        dest: dest(),
        spell: spell.then(|| CombatLogSpell {
            id: 133,
            name: Some("Fireball".into()),
            school: 4,
        }),
        info,
    }
}

const HEAD: &str = "false|Player-1-00000010|Claude|1297|1|\
                    Creature-0-0-0-0-36620-0000000123|Kobold|2632|128";

/// What a Classic handler reads from `CombatLogGetCurrentEventInfo` for `entry`.
fn logged(entry: CombatLogEntry) -> String {
    let mut s = script();
    classic(
        &s,
        "local f = CreateFrame('Frame'); f:RegisterEvent('COMBAT_LOG_EVENT_UNFILTERED')
         f:SetScript('OnEvent', function(_, _, ...)
             Args = select('#', ...); Got = Join(CombatLogGetCurrentEventInfo()) end)",
    );
    s.fire_event("COMBAT_LOG_EVENT_UNFILTERED", entry.event_args("Unknown"));
    no_errors(&s);
    assert_eq!(s.eval::<i64>("return Args").unwrap(), 0, "raised bare");
    text(&s, "Got")
}

fn damage(amount: i32, overkill: i32, absorbed: i32, critical: bool) -> CombatLogInfo {
    CombatLogInfo {
        damage: Some(Damage {
            amount,
            overkill,
            school: 4,
            absorbed,
            critical,
            ..Damage::default()
        }),
        ..CombatLogInfo::default()
    }
}

#[test]
fn combat_log_spell_damage() {
    assert_eq!(
        logged(entry(
            CombatLogEvent::SpellDamage,
            true,
            damage(50, 3, 10, true)
        )),
        format!(
            "100.5|SPELL_DAMAGE|{HEAD}|133|Fireball|4|50|3|4|nil|nil|10|true|false|false|false"
        )
    );
}

#[test]
fn combat_log_swing_damage() {
    assert_eq!(
        logged(entry(
            CombatLogEvent::SwingDamage,
            false,
            damage(17, 0, 0, false)
        )),
        format!("100.5|SWING_DAMAGE|{HEAD}|17|0|4|nil|nil|nil|false|false|false|false")
    );
}

#[test]
fn combat_log_spell_missed_with_and_without_an_amount() {
    let miss = |kind, amount| {
        logged(entry(
            CombatLogEvent::SpellMissed,
            true,
            CombatLogInfo {
                miss: Some(Miss { kind, amount }),
                ..CombatLogInfo::default()
            },
        ))
    };
    assert_eq!(
        miss(MissType::Absorb, Some(12)),
        format!("100.5|SPELL_MISSED|{HEAD}|133|Fireball|4|ABSORB|false|12|false")
    );
    assert_eq!(
        miss(MissType::Dodge, None),
        format!("100.5|SPELL_MISSED|{HEAD}|133|Fireball|4|DODGE|false|nil|false")
    );
}

#[test]
fn combat_log_spell_energize() {
    assert_eq!(
        logged(entry(
            CombatLogEvent::SpellEnergize,
            true,
            CombatLogInfo {
                energize: Some((40, 3)),
                ..CombatLogInfo::default()
            }
        )),
        format!("100.5|SPELL_ENERGIZE|{HEAD}|133|Fireball|4|40|0|3")
    );
}

#[test]
fn combat_log_spell_aura_applied() {
    assert_eq!(
        logged(entry(
            CombatLogEvent::SpellAuraApplied,
            true,
            CombatLogInfo {
                harmful: Some(false),
                ..CombatLogInfo::default()
            }
        )),
        format!("100.5|SPELL_AURA_APPLIED|{HEAD}|133|Fireball|4|BUFF")
    );
}

// ── Events ──────────────────────────────────────────────────────────────────────────────────

/// A Classic frame `F` that appends every event it hears to `SEEN`.
const LISTENER: &str = "
    SEEN = {}
    F = CreateFrame('Frame')
    F:SetScript('OnEvent', function(_, ...) table.insert(SEEN, Join(...)) end)";

fn seen(s: &UiScript) -> String {
    no_errors(s);
    text(s, "table.concat(SEEN, ' ')")
}

#[test]
fn a_spellcast_event_names_the_cast_guid_and_spell_id() {
    let mut s = script();
    classic(&s, LISTENER);
    classic(&s, "F:RegisterEvent('UNIT_SPELLCAST_SUCCEEDED')");
    old(
        &s,
        "local f = CreateFrame('Frame'); f:RegisterEvent('UNIT_SPELLCAST_SUCCEEDED')
         f:SetScript('OnEvent', function(_, ...) OLD = Join(...) end)",
    );
    s.with_event_spell(133, |s| {
        s.fire_unit_event(
            ME,
            "UNIT_SPELLCAST_SUCCEEDED",
            vec![
                ScriptValue::Str("Fireball".into()),
                ScriptValue::Str("Rank 1".into()),
                ScriptValue::Int(7),
            ],
        )
    });
    assert_eq!(
        seen(&s),
        "UNIT_SPELLCAST_SUCCEEDED|player|Cast-3-0-0-0-133-0000000007|133"
    );
    assert_eq!(
        text(&s, "OLD"),
        "UNIT_SPELLCAST_SUCCEEDED|player|Fireball|Rank 1|7"
    );
}

#[test]
fn the_event_spell_nests_and_clears() {
    let mut s = script();
    let now = || super::EVENT_SPELL.get();
    s.with_event_spell(1, |s| {
        s.with_event_spell(2, |_| assert_eq!(now(), 2));
        assert_eq!(now(), 1);
    });
    assert_eq!(now(), 0);
}

#[test]
fn a_power_event_arrives_as_unit_power_update() {
    let mut s = script();
    classic(&s, LISTENER);
    classic(&s, "F:RegisterEvent('UNIT_POWER_UPDATE')");
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    assert_eq!(seen(&s), "UNIT_POWER_UPDATE|player|MANA");
}

#[test]
fn register_unit_event_filters_by_unit() {
    let mut s = script();
    classic(&s, LISTENER);
    classic(
        &s,
        "F:RegisterUnitEvent('UNIT_HEALTH', 'player'); F:RegisterUnitEvent('UNIT_POWER_UPDATE', 'target')",
    );
    for guid in [MOB, ME] {
        s.fire_unit_event(guid, "UNIT_HEALTH", vec![]);
        s.fire_unit_event(guid, "UNIT_MANA", vec![]);
    }
    assert_eq!(seen(&s), "UNIT_POWER_UPDATE|target|MANA UNIT_HEALTH|player");
}

#[test]
fn unregister_event_stops_delivery_and_keeps_a_shared_source() {
    let mut s = script();
    classic(&s, LISTENER);
    classic(
        &s,
        "F:RegisterEvent('UNIT_HEALTH'); F:RegisterEvent('UNIT_POWER_UPDATE')
         F:RegisterEvent('UNIT_POWER_FREQUENT'); F:UnregisterEvent('UNIT_HEALTH')
         F:UnregisterEvent('UNIT_POWER_UPDATE')
         Still = Join(F:IsEventRegistered('UNIT_HEALTH'), F:IsEventRegistered('UNIT_POWER_UPDATE'),
             F:IsEventRegistered('UNIT_POWER_FREQUENT'))",
    );
    assert_eq!(text(&s, "Still"), "false|false|true");
    s.fire_unit_event(ME, "UNIT_HEALTH", vec![]);
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    assert_eq!(seen(&s), "UNIT_POWER_FREQUENT|player|MANA");

    classic(&s, "F:UnregisterEvent('UNIT_POWER_FREQUENT'); SEEN = {}");
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    assert_eq!(seen(&s), "");
}

#[test]
fn nil_arguments_in_the_middle_survive_delivery() {
    let mut s = script();
    classic(&s, LISTENER);
    classic(&s, "F:RegisterEvent('CHAT_MSG_SYSTEM')");
    s.fire_event(
        "CHAT_MSG_SYSTEM",
        vec![
            ScriptValue::Str("a".into()),
            ScriptValue::Nil,
            ScriptValue::Str("c".into()),
            ScriptValue::Nil,
        ],
    );
    s.fire_event("CHAT_MSG_SYSTEM", vec![]);
    assert_eq!(seen(&s), "CHAT_MSG_SYSTEM|a|nil|c|nil CHAT_MSG_SYSTEM");
}

// ── Timers ──────────────────────────────────────────────────────────────────────────────────

fn ticks(s: &mut UiScript, n: usize) {
    for _ in 0..n {
        s.tick(1.0);
    }
    no_errors(s);
}

#[test]
fn after_runs_once_when_due() {
    let mut s = script();
    classic(
        &s,
        "Hits = 0; C_Timer.After(2.5, function() Hits = Hits + 1 end)",
    );
    ticks(&mut s, 2);
    assert_eq!(s.eval::<i64>("return Hits").unwrap(), 0);
    ticks(&mut s, 1);
    assert_eq!(s.eval::<i64>("return Hits").unwrap(), 1);
    ticks(&mut s, 5);
    assert_eq!(s.eval::<i64>("return Hits").unwrap(), 1);
}

#[test]
fn a_ticker_stops_after_its_iterations() {
    let mut s = script();
    classic(
        &s,
        "Hits, Same = 0, true
         T = C_Timer.NewTicker(1, function(t) Hits = Hits + 1; Same = Same and t == T end, 3)",
    );
    ticks(&mut s, 1);
    assert_eq!(text(&s, "Join(Hits, T:IsCancelled())"), "1|false");
    ticks(&mut s, 6);
    assert_eq!(text(&s, "Join(Hits, Same, T:IsCancelled())"), "3|true|true");
}

#[test]
fn cancel_stops_a_ticker_and_a_timer() {
    let mut s = script();
    classic(
        &s,
        "Hits, Once = 0, 0
         T = C_Timer.NewTicker(1, function() Hits = Hits + 1 end)
         U = C_Timer.NewTimer(3, function() Once = Once + 1 end)",
    );
    ticks(&mut s, 2);
    s.run("T:Cancel(); U:Cancel()").unwrap();
    ticks(&mut s, 5);
    assert_eq!(text(&s, "Join(Hits, Once, T:IsCancelled())"), "2|0|true");
}

// ── Nameplates ──────────────────────────────────────────────────────────────────────────────

const OTHER: u64 = 0xF130_008F_0C00_0200;
const THIRD: u64 = 0xF130_008F_0C00_0300;

/// A frame logging every plate and unit event it hears, in `log`.
const PLATE_LOG: &str = r#"
    local log = {}
    PlateLog = log
    local f = CreateFrame("Frame")
    for _, e in ipairs({ "NAME_PLATE_CREATED", "NAME_PLATE_UNIT_ADDED",
        "NAME_PLATE_UNIT_REMOVED", "UNIT_HEALTH", "UNIT_AURA" }) do f:RegisterEvent(e) end
    f:SetScript("OnEvent", function(_, event, a)
        if event == "NAME_PLATE_CREATED" then
            tinsert(log, "created:" .. tostring(a.namePlateUnitToken))
        else
            tinsert(log, event:gsub("NAME_PLATE_UNIT_", "") .. ":" .. a .. ":"
                .. tostring(UnitGUID(a) ~= nil))
        end
    end)
"#;

fn plate_of(guid: u64) -> PlateState {
    PlateState {
        key: guid,
        ..plate("Mob", 50.0, 100.0)
    }
}

/// [`script`] with a `WorldFrame` to hang plates off.
fn plate_script() -> UiScript {
    let mut s = script();
    s.set_screen_size(1024.0, 768.0);
    s.run(r#"WorldFrame = CreateFrame("WorldFrame", "WorldFrame") tinsert = table.insert"#)
        .unwrap();
    s
}

fn show(s: &mut UiScript, guids: &[u64]) {
    let states: Vec<PlateState> = guids.iter().map(|&g| plate_of(g)).collect();
    s.sync_nameplates(geometry(), &walk_of(&states), &states);
    no_errors(s);
}

/// The log since the last take.
fn taken(s: &UiScript) -> String {
    let out = text(s, "table.concat(PlateLog, ' ')");
    s.run("for i = #PlateLog, 1, -1 do PlateLog[i] = nil end")
        .unwrap();
    out
}

#[test]
fn plates_are_named_to_classic_frames_in_the_lowest_free_index() {
    let mut s = plate_script();
    classic(&s, PLATE_LOG);
    show(&mut s, &[MOB, OTHER]);
    assert_eq!(
        taken(&s),
        "created:nil ADDED:nameplate1:true created:nil ADDED:nameplate2:true"
    );
    show(&mut s, &[MOB, OTHER]);
    assert_eq!(taken(&s), "", "a held plate is not named again");

    s.release_nameplate(MOB);
    assert_eq!(taken(&s), "REMOVED:nameplate1:true");
    assert_eq!(text(&s, "tostring(UnitGUID('nameplate1'))"), "nil");

    show(&mut s, &[OTHER, THIRD]);
    assert_eq!(
        taken(&s),
        "ADDED:nameplate1:true",
        "the freed frame and index"
    );

    // A unit that leaves the walk, then every gate refusing.
    show(&mut s, &[OTHER]);
    assert_eq!(taken(&s), "REMOVED:nameplate1:true");
    s.retire_nameplates(&[]);
    assert_eq!(taken(&s), "REMOVED:nameplate2:true");

    // One frame swapping units in one walk.
    show(&mut s, &[MOB]);
    taken(&s);
    show(&mut s, &[THIRD]);
    assert_eq!(taken(&s), "REMOVED:nameplate1:true ADDED:nameplate1:true");
}

#[test]
fn nameplate_tokens_resolve_in_unit_functions_and_c_nameplate() {
    let mut s = plate_script();
    let wolf = UnitState {
        exists: true,
        guid: MOB,
        name: Some("Wolf".into()),
        health: 40,
        ..Default::default()
    };
    s.set_unit("target", Some(wolf.clone()));
    s.set_unit_by_guid(MOB, Some(wolf));
    classic(&s, "");
    show(&mut s, &[OTHER, MOB]);
    classic(
        &s,
        "local two, target = C_NamePlate.GetNamePlateForUnit('nameplate2'), C_NamePlate.GetNamePlateForUnit('target')
         local all = C_NamePlate.GetNamePlates()
         Got = Join(UnitExists('nameplate2'), UnitName('nameplate2'), UnitHealth('NAMEPLATE2'),
             UnitGUID('nameplate2') == UnitGUID('target'), UnitIsUnit('nameplate2', 'target'),
             UnitExists('nameplate3'), two == target, two.namePlateUnitToken, #all, all[2] == two,
             C_NamePlate.GetNamePlateForUnit('player'), C_NamePlate.GetNamePlateForUnit('nameplate9'))",
    );
    assert_eq!(
        text(&s, "Got"),
        "true|Wolf|40|true|true|false|true|nameplate2|2|true|nil|nil"
    );
}

#[test]
fn unit_events_name_a_plate_to_classic_frames_alone() {
    let mut s = plate_script();
    old(
        &s,
        "Heard = {}
         local f, all = CreateFrame('Frame'), CreateFrame('Frame')
         for _, e in ipairs({ 'NAME_PLATE_CREATED', 'NAME_PLATE_UNIT_ADDED', 'UNIT_HEALTH' }) do
             f:RegisterEvent(e)
         end
         all:RegisterAllEvents()
         local function hear() tinsert(Heard, event .. ':' .. tostring(arg1)) end
         f:SetScript('OnEvent', hear)
         all:SetScript('OnEvent', hear)",
    );
    classic(&s, PLATE_LOG);
    classic(
        &s,
        "Unit = {}
         local f = CreateFrame('Frame')
         f:RegisterUnitEvent('UNIT_HEALTH', 'nameplate2')
         f:SetScript('OnEvent', function(_, _, unit) tinsert(Unit, unit) end)",
    );
    show(&mut s, &[OTHER, MOB]);
    taken(&s);
    s.fire_unit_event(MOB, "UNIT_HEALTH", vec![]);
    // A unit no other token names has only its plate's, watched or not.
    s.fire_watch_event(OTHER, "UNIT_HEALTH");
    s.fire_unit_event(THIRD, "UNIT_HEALTH", vec![]);
    no_errors(&s);
    assert_eq!(
        taken(&s),
        "UNIT_HEALTH:target:true UNIT_HEALTH:nameplate2:true UNIT_HEALTH:nameplate1:true"
    );
    assert_eq!(text(&s, "table.concat(Unit, ' ')"), "nameplate2");
    assert_eq!(
        text(&s, "table.concat(Heard, ' ')"),
        "UNIT_HEALTH:target UNIT_HEALTH:target",
        "once from each of the two frames, and no plate"
    );
}

#[test]
fn without_a_classic_addon_a_nameplate_token_stays_a_name() {
    let mut s = plate_script();
    let ask =
        "Join(UnitExists('nameplate1'), UnitGUID('nameplate1'), UnitExists('nameplate1target'))";
    let before = text(&s, ask);
    show(&mut s, &[MOB]);
    assert_eq!(text(&s, ask), before);
    assert_eq!(before, "nil|nil|nil");
}
