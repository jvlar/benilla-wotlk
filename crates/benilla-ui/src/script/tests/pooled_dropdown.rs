//! AceGUI's dropdown box through its widget pool: left, middle and right art, the middle pinned to
//! both ends, on a frame released with its points cleared and reused at another size.

use crate::script::UiScript;

const BOX: &str = r#"
    UIParent = CreateFrame("Frame", "UIParent")
    UIParent:SetPoint("TOPLEFT") UIParent:SetPoint("BOTTOMRIGHT")
    HOST = CreateFrame("Frame", nil, UIParent)
    HOST:SetPoint("CENTER") HOST:SetWidth(600) HOST:SetHeight(400)
    BOXES = {}
    function NewBox()
        local f = CreateFrame("Frame", nil, UIParent)
        local d = CreateFrame("Frame", nil, f)
        d:SetWidth(40) d:SetHeight(32)
        local l = d:CreateTexture(nil, "ARTWORK") l:SetTexture(1, 1, 1) l:SetWidth(25) l:SetHeight(64)
        l:SetPoint("TOPLEFT", 0, 17)
        local m = d:CreateTexture(nil, "ARTWORK") m:SetTexture(1, 1, 1) m:SetWidth(115) m:SetHeight(64)
        m:SetPoint("LEFT", l, "RIGHT")
        local r = d:CreateTexture(nil, "ARTWORK") r:SetTexture(1, 1, 1) r:SetWidth(25) r:SetHeight(64)
        r:SetPoint("LEFT", m, "RIGHT")
        local t = d:CreateFontString(nil, "ARTWORK") t:SetFont("Fonts\\FRIZQT__.TTF", 10)
        t:SetPoint("RIGHT", r, "RIGHT", -43, 2)
        d:SetPoint("TOPLEFT", f, "TOPLEFT", -15, 0) d:SetPoint("BOTTOMRIGHT", f, "BOTTOMRIGHT", 17, 0)
        m:ClearAllPoints() r:ClearAllPoints()
        m:SetPoint("LEFT", l, "RIGHT", 0, 0) m:SetPoint("RIGHT", r, "LEFT", 0, 0)
        r:SetPoint("TOPRIGHT", d, "TOPRIGHT", 0, 17)
        t:ClearAllPoints() t:SetPoint("RIGHT", r, "RIGHT", -43, 2) t:SetPoint("LEFT", l, "LEFT", 25, 2)
        f:Hide()
        BOXES[#BOXES + 1] = { f = f, d = d, l = l, m = m, r = r, t = t }
        return #BOXES
    end
    function Acquire(i, w, y)
        local b = BOXES[i]
        b.f:SetParent(HOST) b.f:SetWidth(w) b.f:SetHeight(44)
        b.f:ClearAllPoints() b.f:SetPoint("TOPLEFT", HOST, "TOPLEFT", 10, -y)
        b.f:Show() b.live = w
    end
    function Release(i)
        local b = BOXES[i]
        b.t:SetText("") b.f:ClearAllPoints() b.f:Hide() b.f:SetParent(UIParent) b.live = nil
    end
    function Broken()
        for i, b in ipairs(BOXES) do
            if b.live then
                local s = b.d:GetEffectiveScale() / b.m:GetParent():GetEffectiveScale()
                local mid = (b.r:GetLeft() or -1) - (b.l:GetRight() or -1)
                local got = (b.m:GetRight() or -9) - (b.m:GetLeft() or 9)
                if math.abs(mid - got) > 0.01 or mid < b.live * s - 60 or not b.t:GetLeft() then
                    return i .. ": middle " .. got .. " wants " .. mid .. " of " .. b.live
                end
            end
        end
    end
"#;

fn session() -> UiScript {
    let mut s = UiScript::new().unwrap();
    s.set_screen_size(1024.0, 768.0);
    s.run(BOX).unwrap();
    s
}

/// The first live box whose middle does not span its ends, or whose text has no place.
fn broken(s: &UiScript) -> Option<String> {
    s.eval::<Option<String>>("return Broken()").unwrap()
}

/// A released widget's cleared frame keeps its last rect, and so does what is anchored to it, on a
/// pass that derives the whole graph as on one that does not.
#[test]
fn what_hangs_off_a_cleared_frame_keeps_its_rect() {
    let mut s = session();
    s.run("NewBox() Acquire(1, 300, 20)").unwrap();
    s.resolve();
    let before: f64 = s.eval("return BOXES[1].m:GetRight()").unwrap();
    s.run("BOXES[1].f:ClearAllPoints()").unwrap();
    s.force_full_layout_resolve();
    s.resolve();
    assert_eq!(
        s.eval::<Option<f64>>("return BOXES[1].m:GetRight()")
            .unwrap(),
        Some(before)
    );
}

/// Random pool traffic; this crate's tests check each incremental pass against a full one.
#[test]
fn a_reused_boxs_middle_always_spans_its_ends() {
    for seed in 1u64..=SEEDS {
        let mut s = session();
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut rnd = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        let mut boxes = 0u64;
        let mut log: Vec<String> = Vec::new();
        for _ in 0..60 {
            let op = match rnd(14) {
                0 | 1 if boxes < 5 => {
                    boxes += 1;
                    format!("Acquire(NewBox(), {}, {})", 60 + rnd(500), rnd(300))
                }
                2..=4 if boxes > 0 => format!(
                    "Acquire({}, {}, {})",
                    1 + rnd(boxes),
                    60 + rnd(500),
                    rnd(300)
                ),
                5 | 6 if boxes > 0 => format!("Release({})", 1 + rnd(boxes)),
                7 if boxes > 0 => format!("BOXES[{}].t:SetText('n{}')", 1 + rnd(boxes), rnd(9)),
                8 => format!("HOST:SetWidth({})", 300 + rnd(500)),
                9 => format!("UIParent:SetScale({})", [0.9, 1.0, 0.64][rnd(3) as usize]),
                10 if boxes > 0 => format!("local _ = BOXES[{}].m:GetLeft()", 1 + rnd(boxes)),
                11 => {
                    s.force_full_layout_resolve();
                    "-- full".into()
                }
                12 => {
                    let asks = s.fontstrings_needing_measure();
                    let m: Vec<_> = asks
                        .iter()
                        .map(|r| (r.id, 40.0, 12.0, 40.0, r.key))
                        .collect();
                    s.set_measured_text(&m);
                    "-- measure".into()
                }
                _ => {
                    s.resolve();
                    "-- resolve".into()
                }
            };
            s.run(&op).unwrap();
            log.push(op);
        }
        s.resolve();
        assert_eq!(broken(&s), None, "seed {seed}: {log:#?}");
    }
}

const SEEDS: u64 = 40;
