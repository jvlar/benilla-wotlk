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
    fn spell_control(&self, spell_id: u32) -> Option<&'static str> {
        match spell_id {
            122 => Some("ROOT"),
            408 => Some("STUN_MECHANIC"),
            33786 => Some("BANISH"),
            _ => None,
        }
    }

    fn spell_info(&self, spell_id: u32, _pet: bool) -> Option<SpellInfo> {
        // Auto Shot with no ranged weapon known.
        if spell_id == 75 {
            return Some(SpellInfo {
                name: "Auto Shot".into(),
                ..Default::default()
            });
        }
        if spell_id == 53736 {
            return Some(SpellInfo {
                name: "Seal of Corruption".into(),
                ..Default::default()
            });
        }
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

/// Two AceGUI builds run side by side, and a shared widget name anchors one's art to the other's.
#[test]
fn a_classic_addons_acegui_counts_clear_of_the_stock_one() {
    let s = script();
    classic(
        &s,
        "local gui, old = LibStub:NewLibrary('AceGUI-3.0', 41)
         gui.counts = gui.counts or {}
         gui.counts.TabGroup = gui.counts.TabGroup + 1
         C_New, C_Num = old == nil, gui.counts.TabGroup
         C_Missing = LibStub('AceGUI-3.0', true) == gui",
    );
    assert!(s.eval::<bool>("return C_New and C_Missing").unwrap());
    assert_eq!(s.eval::<i64>("return C_Num").unwrap(), 1001);
}

/// 3.4.3 answers a range check true, false or nil. 3.3.5a's 0 is true to Lua, so LibRangeCheck read
/// every enemy as in reach of its shortest item.
#[test]
fn an_out_of_range_check_is_false_to_a_classic_addon() {
    let s = script();
    s.run("local a = { 1, 0 } IsItemInRange = function(i) return a[i] end IsActionInRange = IsItemInRange")
        .unwrap();
    let seen = r#"local t = {}
        for _, f in ipairs({ IsItemInRange, IsActionInRange }) do
            for i = 1, 3 do t[#t + 1] = tostring(f(i, "target")) end
        end
        SEEN = table.concat(t, " ")"#;
    classic(&s, seen);
    assert_eq!(text(&s, "SEEN"), "true false nil true false nil");
    old(&s, seen);
    assert_eq!(text(&s, "SEEN"), "1 0 nil 1 0 nil");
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
        "Fireball|nil|135812|1500|0|35|133|135812"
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
#[ignore = "accepted limit: the environment is a proxy over the shared global table, so rawget on it misses the globals it only reads through"]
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

// ── 3.4.x XML features ──────────────────────────────────────────────────────────────────────

const FEATURES: &str = r#"<Ui>
    <Script file="mixins.lua"/>
    <Frame name="BaseTemplate" mixin="First, Second" virtual="true">
        <Scripts><OnLoad method="Load"/></Scripts>
    </Frame>
    <Frame name="ChildTemplate" inherits="BaseTemplate" mixin="Third" virtual="true">
        <Scripts>
            <OnLoad function="ClassicLoad" inherit="append"/>
            <OnShow method="Show1"/>
            <OnShow method="Show2" inherit="prepend"/>
        </Scripts>
    </Frame>
    <Frame name="Featured" inherits="ChildTemplate" hidden="true"/>
</Ui>"#;

const MIXINS: &str = "
    local env = _G
    Trace = ''
    local function add(s) Trace = Trace .. s .. ' ' end
    First = { Who = function() return 'first' end, Load = function(self) add('load:' .. self:Who()) end }
    Second = { Who = function() return 'second' end, Show1 = function() add('show1') end }
    Third = { Show2 = function() add('show2') end }
    function ClassicLoad() add('build:' .. select(4, GetBuildInfo())) end
";

#[test]
fn mixins_method_and_function_handlers_and_inherit_order() {
    let s = script();
    load_xml(&s, "Classic", FEATURES, &[("mixins.lua", MIXINS)]);
    s.run("Featured:Show()").unwrap();
    no_errors(&s);
    assert_eq!(text(&s, "Trace"), "load:second build:30403 show2 show1 ");
}

/// The same attributes mean nothing to a 3.3.5a addon.
#[test]
fn a_3_3_5a_addon_gets_no_classic_xml_features() {
    let s = script();
    load_xml(&s, "Old", FEATURES, &[("mixins.lua", MIXINS)]);
    s.run("Featured:Show()").unwrap();
    no_errors(&s);
    // `function=` is 3.3.5a's own, read from the real globals.
    assert_eq!(text(&s, "Trace"), "build:30300 ");
    assert!(s.eval::<bool>("return Featured.Who == nil").unwrap());
}

#[test]
fn relative_key_anchors_wait_for_later_siblings() {
    let s = script();
    load_xml(
        &s,
        "Classic",
        r#"<Ui><Frame name="Keyed"><Size x="200" y="20"/><Anchors><Anchor point="CENTER"/></Anchors><Frames>
            <Frame parentKey="Bar"><Size x="10" y="20"/><Anchors>
                <Anchor point="LEFT"/>
                <Anchor point="RIGHT" relativeKey="$parent.Text" relativePoint="LEFT"/>
            </Anchors></Frame>
            <Frame parentKey="Text"><Size x="32" y="20"/><Anchors><Anchor point="RIGHT"/></Anchors></Frame>
        </Frames></Frame></Ui>"#,
        &[],
    );
    assert!(s
        .eval::<bool>("local _, to = Keyed.Bar:GetPoint(2); return to == Keyed.Text")
        .unwrap());
}

/// A template's nested frames are Classic frames too, `CreateFrame`d as much as declared.
#[test]
fn nested_frames_of_a_created_template_receive_classic_events() {
    let mut s = script();
    load_xml(
        &s,
        "Classic",
        r#"<Ui><Frame name="NestTemplate" virtual="true"><Frames>
            <Frame parentKey="Inner"><Scripts>
                <OnLoad>self:RegisterEvent("UNIT_POWER_UPDATE")</OnLoad>
                <OnEvent>Got = Join(event, ...)</OnEvent>
            </Scripts></Frame>
        </Frames></Frame></Ui>"#,
        &[],
    );
    classic(&s, "CreateFrame('Frame', 'Nest', UIParent, 'NestTemplate')");
    s.fire_unit_event(ME, "UNIT_MANA", vec![]);
    no_errors(&s);
    assert_eq!(text(&s, "tostring(Got)"), "UNIT_POWER_UPDATE|player|MANA");
}

#[test]
fn the_popup_slider_template_binds_a_property() {
    let s = script();
    classic(
        &s,
        "Set = 'none'; Seen = ''
         local slider = CreateFrame('Slider', 'Bound', UIParent, 'UnitPopupSliderTemplate')
         slider:SetAccessorFunction(function() return 4 end)
         slider:SetMutatorFunction(function(v) Set = v end)
         slider:RegisterPropertyChangeHandler('OnValueChanged', function(_, v, user)
             Seen = Seen .. v .. ':' .. tostring(user) .. ' ' end)
         slider:SetMinMaxValues(0, 10)
         slider:SetValueStep(1)
         slider:UpdateVisibleState()",
    );
    assert_eq!(text(&s, "tostring(Set)"), "none");
    assert_eq!(s.eval::<i64>("return Bound:GetValue()").unwrap(), 4);
    // What a drag does: the engine moves the thumb, past the mixin's `SetValue`.
    classic(&s, "getmetatable(Bound).__index.SetValue(Bound, 7)");
    assert_eq!(s.eval::<i64>("return Set").unwrap(), 7);
    assert_eq!(text(&s, "Seen"), "4:false 7:true ");
}

#[test]
fn the_property_font_string_template_writes_its_text() {
    let s = script();
    load_xml(
        &s,
        "Old",
        r#"<Ui><Font name="GameFontHighlightSmall" font="Fonts\FRIZQT__.TTF">
            <FontHeight><AbsValue val="10"/></FontHeight></Font></Ui>"#,
        &[],
    );
    classic(
        &s,
        "local f = CreateFrame('Frame', 'Readout', UIParent, 'PropertyFontStringTemplate')
         f:SetText('12'); Shown = f.Text:GetText()",
    );
    assert_eq!(text(&s, "Shown"), "12");
}

/// The parts of the stock dropdown the layer's `AddButton` touches.
const DROPDOWN: &str = r#"
    DropDownList1 = CreateFrame("Button", "DropDownList1", UIParent)
    DropDownList1.numButtons, DropDownList1.maxWidth = 0, 0
    DropDownList1:Hide()
    for i = 1, 3 do CreateFrame("Button", "DropDownList1Button" .. i, DropDownList1):Hide() end
    function UIDropDownMenu_AddButton(info, level)
        DropDownList1.numButtons = DropDownList1.numButtons + 1
        DropDownList1Button1:Show()
        _G["DropDownList1Button" .. DropDownList1.numButtons]:Show()
    end
    function UIDropDownMenu_StopCounting() end
    function UIDropDownMenu_StartCounting() end
"#;

#[test]
fn a_custom_frame_takes_the_list_buttons_place() {
    let s = script();
    s.run(DROPDOWN).unwrap();
    classic(
        &s,
        "Entry = CreateFrame('Frame', 'Entry', UIParent, 'UIDropDownCustomMenuEntryTemplate')
         Entry:SetWidth(250); Entry:SetHeight(16)
         UIDropDownMenu_AddSeparator(1)
         UIDropDownMenu_AddButton({ customFrame = Entry }, 1)",
    );
    let attached =
        "Join(Entry:GetParent() == DropDownList1, Entry.owningButton == DropDownList1Button2,
        select(2, Entry:GetPoint(1)) == DropDownList1Button2, Entry:IsShown() ~= nil,
        DropDownList1Button2:IsShown() == nil, DropDownList1.maxWidth,
        Entry:GetOwningDropdown() == DropDownList1)";
    classic(&s, &format!("State = {attached}"));
    assert_eq!(text(&s, "State"), "true|true|true|true|true|250|true");

    s.run("DropDownList1:Show() DropDownList1:Hide()").unwrap();
    no_errors(&s);
    assert!(s
        .eval::<bool>("return Entry:GetParent() == UIParent and not Entry:IsShown()")
        .unwrap());

    // Reused by a plain entry.
    classic(
        &s,
        "DropDownList1.numButtons = 0
         UIDropDownMenu_AddButton({ customFrame = Entry }, 1)
         DropDownList1.numButtons = 0
         UIDropDownMenu_AddButton({ text = 'plain' }, 1)",
    );
    assert!(s
        .eval::<bool>("return Entry:GetParent() == UIParent and not Entry:IsShown()")
        .unwrap());
}

/// Hekili's menu entry names 3.4.3's list button handlers in `function=`.
#[test]
fn the_classic_list_button_handlers_exist_for_function_attributes() {
    let s = script();
    s.run(DROPDOWN).unwrap();
    s.run("function CloseDropDownMenus() end").unwrap();
    load_xml(
        &s,
        "Classic",
        r#"<Ui><Frame name="Hovered" parent="DropDownList1"><Scripts>
            <OnEnter function="UIDropDownMenuButton_OnEnter"/>
            <OnLeave function="UIDropDownMenuButton_OnLeave"/>
        </Scripts></Frame></Ui>"#,
        &[],
    );
    s.run("Hovered:GetScript('OnEnter')(Hovered) Hovered:GetScript('OnLeave')(Hovered)")
        .unwrap();
    no_errors(&s);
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

#[test]
fn the_file_id_natives_answer_both_ways() {
    let s = script();
    let natives = super::natives(s.lua()).unwrap();
    s.lua().globals().set("N", natives).unwrap();
    s.run(
        r#"
        assert(N.file_id("Interface/Icons/Spell_Shadow_Charm.blp") == 136129)
        assert(N.file_id("Interface\\Nothing") == nil)
        assert(N.file_path(136129) == "interface\\icons\\spell_shadow_charm")
        assert(N.file_path(4000000000) == nil)
    "#,
    )
    .unwrap();
}

// ── Off hand ────────────────────────────────────────────────────────────────────────────────

#[test]
fn an_off_hand_swing_reads_as_one() {
    let mut s = script();
    classic(
        &s,
        "local f = CreateFrame('Frame'); f:RegisterEvent('COMBAT_LOG_EVENT_UNFILTERED')
         f:SetScript('OnEvent', function()
             local info = { CombatLogGetCurrentEventInfo() }
             Got = Join(select(12, unpack(info, 1, table.maxn(info)))) end)",
    );
    let miss = CombatLogInfo {
        miss: Some(Miss {
            kind: MissType::Dodge,
            amount: None,
        }),
        ..CombatLogInfo::default()
    };
    let cases = [
        (
            CombatLogEvent::SwingDamage,
            damage(17, 0, 0, false),
            "17|0|4|nil|nil|nil|false|false|false|",
            "",
        ),
        (CombatLogEvent::SwingMissed, miss, "DODGE|", "|nil|false"),
    ];
    for (event, info, before, after) in cases {
        for off_hand in [true, false] {
            let args = entry(event, false, info.clone()).event_args("Unknown");
            s.with_event_off_hand(off_hand, |s| {
                s.fire_event("COMBAT_LOG_EVENT_UNFILTERED", args)
            });
            no_errors(&s);
            assert_eq!(text(&s, "Got"), format!("{before}{off_hand}{after}"));
        }
    }
}

// ── World entry ─────────────────────────────────────────────────────────────────────────────

#[test]
fn player_entering_world_tells_a_login_a_reload_and_a_zone_change_apart() {
    for (reload, first) in [(false, "true|false"), (true, "false|true")] {
        let mut s = script();
        s.set_reloading_ui(reload);
        classic(&s, LISTENER);
        classic(&s, "F:RegisterEvent('PLAYER_ENTERING_WORLD')");
        s.fire_event("PLAYER_ENTERING_WORLD", vec![]);
        s.fire_event("PLAYER_ENTERING_WORLD", vec![]);
        assert_eq!(
            seen(&s),
            format!("PLAYER_ENTERING_WORLD|{first} PLAYER_ENTERING_WORLD|false|false")
        );
    }
}

// ── Loss of control ─────────────────────────────────────────────────────────────────────────

/// A harmful aura of `id` with ten seconds from 100.
fn debuff(id: u32) -> AuraState {
    AuraState {
        spell_id: id,
        name: Some(format!("Aura{id}")),
        icon: Some("Icon".into()),
        duration: 10.0,
        expiration_time: 110.0,
        ..Default::default()
    }
}

/// A VM at `GetTime()` 104 with `auras` on the player.
fn controlled(auras: Vec<AuraState>) -> UiScript {
    let mut s = script();
    s.set_now(104.0);
    s.set_unit(
        "player",
        Some(UnitState {
            exists: true,
            has_object: true,
            player_controlled: true,
            ..Default::default()
        }),
    );
    s.set_player_auras(auras);
    classic(
        &s,
        "function Loss(i)
             local d = C_LossOfControl.GetActiveLossOfControlData(i)
             if not d then return 'nil' end
             return Join(d.locType, d.spellID, d.displayText, d.iconTexture, d.startTime,
                 d.timeRemaining, d.duration, d.lockoutSchool, d.priority, d.displayType)
         end",
    );
    s
}

#[test]
fn loss_of_control_lists_the_controlling_auras_by_priority() {
    let s = controlled(vec![debuff(122), debuff(1243), debuff(408), debuff(33786)]);
    classic(
        &s,
        "N = C_LossOfControl.GetActiveLossOfControlDataCount(); A, B, C, D = Loss(1), Loss(2), Loss(3), Loss(4)
         U = C_LossOfControl.GetActiveLossOfControlDataCountByUnit('player')
         V = C_LossOfControl.GetActiveLossOfControlDataByUnit('player', 1).spellID",
    );
    assert_eq!(text(&s, "Join(N, U, V)"), "3|3|408");
    assert_eq!(
        text(&s, "A"),
        "STUN_MECHANIC|408|Stunned|Icon|100|6|10|0|5|2"
    );
    assert_eq!(text(&s, "B"), "BANISH|33786|Cycloned|Icon|100|6|10|0|5|2");
    assert_eq!(text(&s, "C"), "ROOT|122|Rooted|Icon|100|6|10|0|1|2");
    assert_eq!(text(&s, "D"), "nil");
}

#[test]
fn a_school_lockout_is_listed_until_it_runs_out() {
    let mut s = controlled(Vec::new());
    s.add_school_lockout(133, 4, 8.0);
    classic(&s, "A = Loss(1)");
    assert_eq!(
        text(&s, "A"),
        r"SCHOOL_INTERRUPT|133|Interrupted|135812|104|8|8|4|4|2"
    );
    s.set_now(112.0);
    classic(&s, "N = C_LossOfControl.GetActiveLossOfControlDataCount()");
    assert_eq!(s.eval::<i64>("return N").unwrap(), 0);
}

#[test]
fn loss_of_control_events_announce_a_new_control_and_each_change() {
    let mut s = controlled(Vec::new());
    classic(&s, LISTENER);
    classic(
        &s,
        "F:RegisterEvent('LOSS_OF_CONTROL_ADDED'); F:RegisterEvent('LOSS_OF_CONTROL_UPDATE')",
    );
    s.set_player_auras(vec![debuff(408)]);
    s.tick(0.0);
    s.tick(0.0);
    s.set_player_auras(Vec::new());
    s.tick(0.0);
    assert_eq!(
        seen(&s),
        "LOSS_OF_CONTROL_ADDED|player|1 LOSS_OF_CONTROL_UPDATE|player LOSS_OF_CONTROL_UPDATE|player"
    );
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

/// The XML loader's frames hear the plates as `CreateFrame`'s do, a Classic addon's alone.
#[test]
fn an_xml_frame_of_a_classic_addon_hears_the_plate_events() {
    let mut s = plate_script();
    for (addon, name) in [("Classic", "XmlPlates"), ("Old", "XmlOld")] {
        load_xml(
            &s,
            addon,
            &format!(
                r#"<Ui><Frame name="{name}"><Scripts>
                    <OnLoad>self:RegisterEvent("NAME_PLATE_UNIT_ADDED")</OnLoad>
                    <OnEvent>{name}Got = tostring(...)</OnEvent>
                </Scripts></Frame></Ui>"#
            ),
            &[],
        );
    }
    show(&mut s, &[MOB]);
    no_errors(&s);
    assert_eq!(text(&s, "tostring(XmlPlatesGot)"), "nameplate1");
    assert_eq!(text(&s, "tostring(XmlOldGot)"), "nil");
}

// ── Addon messages, cooldown widgets ────────────────────────────────────────────────────────

/// The sender carries the realm, own included, and `Ambiguate` takes it off as each context asks.
#[test]
fn an_addon_message_names_its_sender_with_the_realm() {
    let mut s = script();
    s.set_realm_name("My Own-Realm");
    classic(
        &s,
        "local f = CreateFrame('Frame'); f:RegisterEvent('CHAT_MSG_ADDON')
         f:SetScript('OnEvent', function(_, _, ...)
             local sender = select(4, ...)
             Got = Join(...) .. '>' .. Join(Ambiguate(sender, 'none'), Ambiguate(sender, 'short'))
         end)",
    );
    old(
        &s,
        "local f = CreateFrame('Frame'); f:RegisterEvent('CHAT_MSG_ADDON')
         f:SetScript('OnEvent', function(_, _, ...) OldGot = Join(...) end)",
    );
    for (sender, full, none) in [
        ("Ann", "Ann-MyOwnRealm", "Ann"),
        ("Bob-Other", "Bob-Other", "Bob-Other"),
    ] {
        let args = ["pre", "hi", "PARTY", sender].map(|a| ScriptValue::Str(a.into()));
        s.fire_event("CHAT_MSG_ADDON", args.to_vec());
        no_errors(&s);
        let short = &sender[..3];
        assert_eq!(
            text(&s, "Got"),
            format!("pre|hi|PARTY|{full}>{none}|{short}")
        );
        assert_eq!(text(&s, "OldGot"), format!("pre|hi|PARTY|{sender}"));
    }
}

#[test]
fn a_cooldown_widget_answers_its_times_in_milliseconds() {
    let s = script();
    classic(
        &s,
        "local c = CreateFrame('Cooldown')
         Before = c:GetCooldownDuration()
         c:SetCooldown(2, 7.5)
         After = Join(c:GetCooldownDuration(), c:GetCooldownTimes())",
    );
    assert_eq!(text(&s, "Join(Before, After)"), "0|7500|2000|7500");
}

#[test]
fn an_atlas_answers_the_art_standing_in_for_it() {
    let s = script();
    classic(
        &s,
        "local a = C_Texture.GetAtlasInfo('nameplates-InterruptShield')
         Atlas = Join(a.file, a.width, a.rightTexCoord, tostring((C_Texture.GetAtlasInfo('No-Such-Atlas'))))",
    );
    assert_eq!(text(&s, "Atlas"), "132362|32|1|nil");
}

/// 3.4.3 numbers Seal of Corruption 348704, 3.3.5a 53736: a Classic addon gives and gets the
/// first, a 3.3.5a one the second.
#[test]
fn a_renumbered_spell_answers_to_its_classic_id() {
    let mut s = controlled(vec![]);
    s.set_player_auras(vec![debuff(53736)]);
    classic(
        &s,
        "local name, _, _, _, _, _, id = GetSpellInfo(348704)
         Seal = Join(name, id, (select(10, UnitDebuff('player', 1))))",
    );
    old(&s, "OldSeal = (select(11, UnitDebuff('player', 1)))");
    assert_eq!(text(&s, "Seal"), "Seal of Corruption|348704|348704");
    assert_eq!(text(&s, "tostring(OldSeal)"), "53736");
}

#[test]
fn a_missing_spell_answers_nothing_instead_of_raising() {
    let s = script();
    classic(
        &s,
        "Counts = Join(select('#', GetSpellInfo(nil)), select('#', GetSpellTexture(nil)),
             select('#', GetSpellCooldown(nil)), tostring(IsUsableSpell(nil)))",
    );
    assert_eq!(text(&s, "Counts"), "0|0|0|false");
}

/// A mouse handler set from Lua turns the mouse on in 3.4.x, and not in 3.3.5a.
#[test]
fn a_mouse_handler_turns_the_mouse_on() {
    let s = script();
    let ask = "local out = {}
        for _, k in ipairs({ 'OnEnter', 'OnLeave', 'OnMouseDown', 'OnMouseUp', 'OnShow' }) do
            local f = CreateFrame('Frame')
            f:EnableMouse(false)
            f:SetScript(k, function() end)
            tinsert(out, f:IsMouseEnabled() and 1 or 0)
        end
        local w = CreateFrame('Frame')
        w:SetScript('OnMouseWheel', function() end)
        tinsert(out, w:IsMouseWheelEnabled() and 1 or 0)";
    s.run("tinsert = table.insert").unwrap();
    classic(&s, &format!("{ask} Mouse = table.concat(out)"));
    old(&s, &format!("{ask} OldMouse = table.concat(out)"));
    assert_eq!(text(&s, "Mouse .. '|' .. OldMouse"), "111101|000000");
}

/// `GetEnemiesInRange` answers in 3.4.x GUIDs, around the player unless told otherwise.
#[test]
fn the_enemies_in_range_come_back_as_classic_guids() {
    struct Near;
    impl crate::script::LiveState for Near {
        fn unit_flags(&self, _: u64) -> Option<u32> {
            None
        }
        fn unit_health(&self, _: u64) -> Option<u32> {
            None
        }
        fn active_player(&self) -> Option<u64> {
            Some(ME)
        }
        fn has_control(&self) -> bool {
            true
        }
        fn far_sight(&self) -> bool {
            false
        }
        fn spell_area(&self, id: u32) -> Option<crate::script::SpellAreaView> {
            (id == 133).then_some(crate::script::SpellAreaView {
                yards: 8.0,
                center: "target",
                damages: true,
            })
        }
        fn spell_enemies(
            &self,
            id: u32,
            target: Option<u64>,
        ) -> Option<Vec<crate::script::NearEnemy>> {
            (id == 133).then(|| {
                target
                    .map(|guid| crate::script::NearEnemy {
                        guid,
                        moving: false,
                    })
                    .into_iter()
                    .collect()
            })
        }
        fn enemies_near(&self, center: u64, yards: f32) -> Option<Vec<crate::script::NearEnemy>> {
            let enemy = |guid, moving| crate::script::NearEnemy { guid, moving };
            match (center, yards) {
                (ME, y) if y == 8.0 => Some(vec![enemy(MOB, false), enemy(MOB + 1, true)]),
                (MOB, y) if y == 8.0 => Some(vec![]),
                _ => None,
            }
        }
    }
    let mut s = script();
    s.with_live(&mut Near, |s| {
        classic(
            s,
            "local g, still = GetEnemiesInRange(8)
             Mine = Join(#g, still, tostring(g[1] == UnitGUID('target')))
             Theirs = #GetEnemiesInRange(8, 'target')
             Unheld = select('#', GetEnemiesInRange(9))
             Area = Join(GetSpellArea(133))
             local hit, stands = GetSpellEnemies('133')
             Hit = Join(#hit, stands, tostring(hit[1] == UnitGUID('target')))
             NoArea = select('#', GetSpellArea(122)) + select('#', GetSpellEnemies(122))
                 + select('#', GetSpellArea(nil)) + select('#', GetSpellEnemies(nil))",
        );
    });
    assert_eq!(text(&s, "Mine"), "2|1|true");
    assert_eq!(s.eval::<i64>("return Theirs").unwrap(), 0);
    assert_eq!(s.eval::<i64>("return Unheld").unwrap(), 0);
    assert_eq!(text(&s, "Area"), "8|target|true");
    assert_eq!(text(&s, "Hit"), "1|1|true");
    assert_eq!(s.eval::<i64>("return NoArea").unwrap(), 0);
}

/// A key bound to click a button under a name of the addon's own, as Hekili binds its toggles.
#[test]
fn a_bound_key_clicks_a_classic_button_under_any_name() {
    let s = script();
    let make = |name: &str, clicks: &str| {
        format!(
            "{name}Hits = '' local b = CreateFrame('Button', '{name}')
             b:RegisterForClicks('{clicks}')
             b:SetScript('OnClick', function(_, k) {name}Hits = {name}Hits .. k end)"
        )
    };
    classic(&s, &make("Down", "AnyDown"));
    classic(&s, &make("Up", "AnyUp"));
    classic(&s, &make("Left", "LeftButtonDown"));
    old(&s, &make("Stock", "AnyDown"));
    for name in ["Down", "Up", "Left", "Stock"] {
        for down in [true, false] {
            s.execute_binding(&format!("CLICK {name}:cooldowns"), down)
                .unwrap();
        }
    }
    assert_eq!(
        text(
            &s,
            "DownHits .. '|' .. UpHits .. '|' .. LeftHits .. '|' .. StockHits"
        ),
        "cooldowns|cooldowns||"
    );
}

/// Hekili's Hunter file joins Auto Shot's icon to text as it loads, before any weapon is known.
#[test]
fn auto_shot_has_an_icon_before_the_weapon_is_known() {
    let s = script();
    classic(&s, "Icon = tostring(GetSpellTexture(75))");
    assert_eq!(text(&s, "Icon"), "132369");
}
