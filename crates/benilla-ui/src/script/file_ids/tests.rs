use crate::markup::TextureSpec;
use crate::script::UiScript;

const CHARM: &str = "interface\\icons\\spell_shadow_charm";
const BOOK: &str = "interface\\buttons\\ui-microbutton-spellbook-up";
/// An id no row carries.
const UNKNOWN: u32 = 4_000_000_000;

#[test]
fn the_table_is_sorted_and_answers_both_ways() {
    assert!(super::rows().windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(super::path(136129), Some(CHARM));
    assert_eq!(
        super::path(188523),
        Some("tileset\\generic\\checkers"),
        "the one non-interface row"
    );
    assert_eq!(super::path(UNKNOWN), None);
    for path in [
        CHARM,
        "Interface\\Icons\\Spell_Shadow_Charm",
        "interface/icons/spell_shadow_charm.blp",
        "INTERFACE\\ICONS\\SPELL_SHADOW_CHARM.BLP",
    ] {
        assert_eq!(super::id(path), Some(136129), "{path}");
    }
    assert_eq!(super::id("interface\\icons\\no_such_icon"), None);
}

fn run(chunk: &str) {
    let s = UiScript::new().unwrap();
    s.run(&format!(
        "CHARM, BOOK, UNKNOWN = [[{CHARM}]], [[{BOOK}]], {UNKNOWN}
         F = CreateFrame('Frame') T = F:CreateTexture()
         {chunk}"
    ))
    .unwrap();
}

#[test]
fn set_texture_takes_a_file_id() {
    run("T:SetTexture(136129) assert(T:GetTexture() == CHARM)
         T:SetTexture(130810, true) assert(T:GetTexture() == BOOK)
         T:SetTexture(UNKNOWN) assert(T:GetTexture() == nil)");
}

#[test]
fn set_texture_keeps_the_colour_form() {
    run(
        "T:SetTexture(136129, 0, 0) assert(T:GetTexture() == 'Solid Texture')
         T:SetTexture(2, '0', 0) assert(T:GetTexture() == 'Solid Texture')
         T:SetTexture(1) assert(T:GetTexture() == 'Solid Texture')
         T:SetTexture(0) assert(T:GetTexture() == 'Solid Texture')
         T:SetTexture(0.5) assert(T:GetTexture() == 'Solid Texture')
         T:SetTexture(255) assert(T:GetTexture() == 'Solid Texture', 'below the ids')",
    );
}

#[test]
fn button_and_check_button_setters_take_a_file_id() {
    run("local b = CreateFrame('CheckButton')
         for _, k in ipairs({'Normal', 'Pushed', 'Highlight', 'Disabled', 'Checked',
                             'DisabledChecked'}) do
             local set, get = b['Set' .. k .. 'Texture'], b['Get' .. k .. 'Texture']
             set(b, 136129) assert(get(b):GetTexture() == CHARM, k)
             set(b, UNKNOWN) assert(get(b):GetTexture() == '4000000000', k)
             set(b, 1, 1, 1) assert(get(b):GetTexture() == '1', k)
         end");
}

#[test]
fn status_bar_and_slider_setters_take_a_file_id() {
    run(
        "for kind, name in pairs({StatusBar = 'StatusBarTexture', Slider = 'ThumbTexture'}) do
             local w = CreateFrame(kind)
             local set, get = w['Set' .. name], w['Get' .. name]
             set(w, 136129) assert(get(w):GetTexture() == CHARM, kind)
             set(w, 130810, 'OVERLAY') assert(get(w):GetTexture() == BOOK, kind)
             set(w, UNKNOWN) assert(get(w):GetTexture() == nil, kind)
             set(w, 136129, 0, 0) assert(get(w):GetTexture() == 'Solid Texture', kind)
         end",
    );
}

#[test]
fn set_backdrop_takes_file_ids() {
    run("F:SetBackdrop({ bgFile = 136129, edgeFile = 130810 })
         local b = F:GetBackdrop()
         assert(b.bgFile == CHARM and b.edgeFile == BOOK)
         F:SetBackdrop({ bgFile = UNKNOWN, edgeFile = 'edge' })
         b = F:GetBackdrop()
         assert(b.bgFile == '' and b.edgeFile == 'edge')");
}

#[test]
fn markup_takes_a_file_id() {
    let path = |spec| TextureSpec::parse(spec).unwrap().path;
    assert_eq!(path("136129:0"), CHARM);
    assert_eq!(path("4000000000:0"), "4000000000");
    assert_eq!(path("1:0"), "1");
    assert_eq!(path("Interface\\Foo:0"), "Interface\\Foo");
}
