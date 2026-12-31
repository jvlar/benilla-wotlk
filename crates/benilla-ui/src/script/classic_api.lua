-- The WotLK Classic (3.4.3) addon API over the 3.3.5a one. Runs once per VM, on the first addon
-- whose `## Interface` is 3.4.x; returns the environment those addons' chunks run in.
--
-- A name set in `env` shadows the 3.3.5a global for Classic addons only. Every other read and
-- every new global goes to the shared `_G`. Where 3.3.5a holds no data for an answer, the comment
-- beside it starts with "NO DATA".

local N = ...
local G = _G
local env = setmetatable({}, { __index = G, __newindex = G })
local function def(name, value) rawset(env, name, value) end

local type, select, pairs, ipairs, next, rawget, rawset = type, select, pairs, ipairs, next, rawget, rawset
local tostring, tonumber, unpack, pcall, setmetatable, getmetatable = tostring, tonumber, unpack, pcall, setmetatable, getmetatable
local format, tinsert, tremove, floor, band = string.format, table.insert, table.remove, math.floor, bit.band
local GetTime = GetTime

def("_G", env)
def("getglobal", function(name) return env[name] end)

-- 3.4.x names an icon by its file id. A texture the id list lacks, a server's own say, keeps its
-- path, which every texture call takes too.
local function iconID(path) return path and N.file_id and N.file_id(path) or path end

-- The spells 3.4.3 numbers otherwise than 3.3.5a. Past `N` and `spellInfo` this layer holds the
-- 3.4.3 number, which is the one Classic addons give and get.
local renumbered = { [348704] = 53736 } -- Seal of Corruption
local classicIDs = {}
for classic, native in pairs(renumbered) do classicIDs[native] = classic end
local function nativeID(id) return renumbered[tonumber(id)] or id end
local function classicID(id) return classicIDs[id] or id end
local function spellInfo(id) return G.GetSpellInfo(nativeID(id)) end
for _, name in ipairs({ "known", "usable", "current", "has_range", "in_range", "base_cooldown", "control" }) do
	local native = N[name]
	N[name] = function(id, ...) return native(nativeID(id), ...) end
end
for _, name in ipairs({ "event_spell", "cast_spell", "form_spell", "item_spell", "talent_spell" }) do
	local native = N[name]
	N[name] = function(...) return classicID((native(...))) end
end
local nativeSpell = N.spell
-- 3.3.5a raises for a missing spell; 3.4.x answers nothing.
function N.spell(spell, ...)
	if spell == nil then return end
	if (...) == nil then spell = nativeID(spell) end
	local id, pet = nativeSpell(spell, ...)
	return classicID(id), pet
end

local function flag(v) return (v and v ~= 0) and true or false end

-- ── Lua and utility layer ───────────────────────────────────────────────────────────────────

-- `loadstring` compiles into the caller's world, so a Classic addon's strings read Classic names.
def("loadstring", function(source, name)
	local chunk, err = G.loadstring(source, name)
	if chunk then setfenv(chunk, env) end
	return chunk, err
end)

-- 3.4.x passes extra arguments through to the protected function.
local xpcall5 = xpcall
local function xpcallArgs(func, handler, ...)
	local n = select("#", ...)
	if n == 0 then return xpcall5(func, handler) end
	local args = { ... }
	return xpcall5(function() return func(unpack(args, 1, n)) end, handler)
end
def("xpcall", xpcallArgs)

local function report(err) return geterrorhandler()(err) end
local function results(ok, ...) if ok then return ... end end
def("securecallfunction", function(func, ...) return results(xpcallArgs(func, report, ...)) end)

-- An error a client function raised inside a coroutine comes out of `resume` as the host's own
-- value; 3.4.x hands over its text.
local coroutines = {}
for name, func in pairs(coroutine) do coroutines[name] = func end
local function resumed(ok, first, ...)
	if not ok and type(first) == "userdata" then first = tostring(first) end
	return ok, first, ...
end
function coroutines.resume(...) return resumed(coroutine.resume(...)) end
def("coroutine", coroutines)

local function Mixin(object, ...)
	for i = 1, select("#", ...) do
		for k, v in pairs((select(i, ...))) do object[k] = v end
	end
	return object
end
local function CreateFromMixins(...) return Mixin({}, ...) end
def("Mixin", Mixin)
def("CreateFromMixins", CreateFromMixins)
def("CreateAndInitFromMixin", function(mixin, ...)
	local object = CreateFromMixins(mixin)
	object:Init(...)
	return object
end)
def("Round", function(v) if v < 0 then return math.ceil(v - 0.5) end return floor(v + 0.5) end)
def("Clamp", function(v, lo, hi) if v > hi then return hi elseif v < lo then return lo end return v end)
def("Lerp", function(a, b, t) return a + (b - a) * t end)

-- Colours.
local ColorMixin = {}
function ColorMixin:SetRGBA(r, g, b, a) self.r, self.g, self.b, self.a = r, g, b, a end
function ColorMixin:SetRGB(r, g, b) self:SetRGBA(r, g, b, nil) end
function ColorMixin:GetRGB() return self.r, self.g, self.b end
function ColorMixin:GetRGBA() return self.r, self.g, self.b, self.a end
function ColorMixin:GetRGBAsBytes() return floor(self.r * 255 + 0.5), floor(self.g * 255 + 0.5), floor(self.b * 255 + 0.5) end
function ColorMixin:GenerateHexColor() return format("ff%02x%02x%02x", self:GetRGBAsBytes()) end
function ColorMixin:GenerateHexColorMarkup() return "|c" .. self:GenerateHexColor() end
function ColorMixin:WrapTextInColorCode(text) return "|c" .. self:GenerateHexColor() .. tostring(text) .. "|r" end
function ColorMixin:IsEqualTo(o) return self.r == o.r and self.g == o.g and self.b == o.b and self.a == o.a end
local function CreateColor(r, g, b, a)
	local color = CreateFromMixins(ColorMixin)
	color:SetRGBA(r, g, b, a)
	return color
end
def("ColorMixin", ColorMixin)
def("CreateColor", CreateColor)
def("WrapTextInColorCode", function(text, hex) return "|c" .. hex .. text .. "|r" end)

local classColors = {}
for class, c in pairs(RAID_CLASS_COLORS) do
	local color = CreateColor(c.r, c.g, c.b)
	color.colorStr = color:GenerateHexColor()
	classColors[class] = color
end
def("RAID_CLASS_COLORS", classColors)
def("GetClassColor", function(class)
	local c = classColors[class]
	if c then return c.r, c.g, c.b, c.colorStr end
	return 1, 1, 1, "ffffffff"
end)

-- Object pools, with the fields of the client's own ObjectPoolMixin.
local PoolMixin = {}
function PoolMixin:OnLoad(create, reset)
	self.creationFunc, self.resetterFunc = create, reset
	self.activeObjects, self.inactiveObjects, self.numActiveObjects = {}, {}, 0
end
function PoolMixin:Acquire()
	local object = tremove(self.inactiveObjects)
	local new = not object
	if new then
		object = self.creationFunc(self)
		if self.resetterFunc and not self.disallowResetIfNew then self.resetterFunc(self, object) end
	end
	self.activeObjects[object] = true
	self.numActiveObjects = self.numActiveObjects + 1
	return object, new
end
function PoolMixin:Release(object)
	if not self.activeObjects[object] then return false end
	tinsert(self.inactiveObjects, object)
	self.activeObjects[object] = nil
	self.numActiveObjects = self.numActiveObjects - 1
	if self.resetterFunc then self.resetterFunc(self, object) end
	return true
end
function PoolMixin:ReleaseAll() for object in pairs(self.activeObjects) do self:Release(object) end end
function PoolMixin:EnumerateActive() return pairs(self.activeObjects) end
function PoolMixin:GetNextActive(current) return (next(self.activeObjects, current)) end
function PoolMixin:EnumerateInactive() return ipairs(self.inactiveObjects) end
function PoolMixin:IsActive(object) return self.activeObjects[object] ~= nil end
function PoolMixin:GetNumActive() return self.numActiveObjects end
function PoolMixin:SetResetDisallowedIfNew(disallowed) self.disallowResetIfNew = disallowed end
function PoolMixin:GetTemplate() return self.template end
def("ObjectPoolMixin", PoolMixin)
local function pool(create, reset, template)
	local object = CreateFromMixins(PoolMixin)
	object:OnLoad(create, reset)
	object.template = template
	return object
end
local function hideAndClear(_, region) region:Hide() region:ClearAllPoints() end
def("CreateObjectPool", function(create, reset) return pool(create, reset) end)
def("FramePool_Hide", function(_, frame) frame:Hide() end)
def("FramePool_HideAndClearAnchors", hideAndClear)
def("TexturePool_HideAndClearAnchors", hideAndClear)
def("CreateFramePool", function(kind, parent, template, reset)
	return pool(function() return env.CreateFrame(kind, nil, parent, template) end, reset or hideAndClear, template)
end)
def("CreateTexturePool", function(parent, layer, sub, template, reset)
	return pool(function() return parent:CreateTexture(nil, layer, template, sub) end, reset or hideAndClear, template)
end)
def("CreateFontStringPool", function(parent, layer, sub, template, reset)
	return pool(function() return parent:CreateFontString(nil, layer, template, sub) end, reset or hideAndClear, template)
end)

-- Classic addons carry newer builds of the shared libraries. Their own LibStub keeps those builds,
-- which speak this API, from replacing the ones 3.3.5a addons run on.
local LibStub = { libs = {}, minors = {}, minor = 2 }
-- Both builds of AceGUI name widgets by a count ("AceGUITabGroup1Tab1"), and a template's "$parentLeft"
-- finds the first widget of that name: this build counts from 1001, clear of the 3.3.5a addons' own.
LibStub.libs["AceGUI-3.0"] = { counts = setmetatable({}, { __index = function() return 1000 end }) }
function LibStub:NewLibrary(major, minor)
	assert(type(major) == "string", "Bad argument #2 to `NewLibrary' (string expected)")
	minor = assert(tonumber(string.match(minor, "%d+")), "Minor version must either be a number or contain a number.")
	local old = self.minors[major]
	if old and old >= minor then return nil end
	self.minors[major], self.libs[major] = minor, self.libs[major] or {}
	return self.libs[major], old
end
function LibStub:GetLibrary(major, silent)
	if not self.libs[major] then
		if not silent then error(("Cannot find a library instance of %q."):format(tostring(major)), 2) end
		-- An optional library only a 3.3.5a addon carries, such as Bartender4's action buttons.
		local shared = G.LibStub
		if type(shared) == "table" and shared.GetLibrary then return shared:GetLibrary(major, true) end
	end
	return self.libs[major], self.minors[major]
end
function LibStub:IterateLibraries() return pairs(self.libs) end
setmetatable(LibStub, { __call = LibStub.GetLibrary })
def("LibStub", LibStub)

-- ── Client identity ─────────────────────────────────────────────────────────────────────────

def("GetBuildInfo", function() return "3.4.3", "54261", "Apr 10 2024", 30403 end)
def("WOW_PROJECT_MAINLINE", 1)
def("WOW_PROJECT_CLASSIC", 2)
def("WOW_PROJECT_BURNING_CRUSADE_CLASSIC", 5)
def("WOW_PROJECT_WRATH_CLASSIC", 11)
def("WOW_PROJECT_ID", 11)
def("LE_EXPANSION_LEVEL_CURRENT", 2)
-- Strings the 3.3.5a locale files lack.
def("BEST", "Best")
def("CAPACITANCE_SHIPMENT_COOLDOWN", "Cooldown: %s")
def("SPELL_MAX_CHARGES", "%d Charges")
def("LE_PARTY_CATEGORY_HOME", 1)
def("LE_PARTY_CATEGORY_INSTANCE", 2)
-- NO DATA: a private realm belongs to no Blizzard region; 1 is the US client's answer.
def("GetCurrentRegion", function() return 1 end)
def("GetCurrentRegionName", function() return "US" end)
def("GetServerTime", function() return time() end)
def("GetNormalizedRealmName", function() return (GetRealmName():gsub("[%s%-]", "")) end)
-- "Name-Realm" without its realm: always for "short", for the player's own realm otherwise.
def("Ambiguate", function(fullName, context)
	local name, realm = fullName:match("^([^%-]+)%-(.+)$")
	if name and (context == "short" or realm == env.GetNormalizedRealmName()) then return name end
	return fullName
end)
-- Classic keeps 3.3.5a's power 4 for a pet's happiness, and numbers combo points 14.
def("Enum", {
	PowerType = {
		HealthCost = -2, None = -1, Mana = 0, Rage = 1, Focus = 2, Energy = 3, Happiness = 4,
		Runes = 5, RunicPower = 6, SoulShards = 7, LunarPower = 8, HolyPower = 9, Alternate = 10,
		Maelstrom = 11, Chi = 12, Insanity = 13, ComboPoints = 14, Obsolete2 = 15,
		ArcaneCharges = 16, Fury = 17, Pain = 18, Essence = 19, RuneBlood = 20, RuneFrost = 21,
		RuneUnholy = 22, AlternateQuest = 23, AlternateEncounter = 24, AlternateMount = 25, NumPowerTypes = 26,
	},
})
def("C_AddOns", { GetAddOnMetadata = GetAddOnMetadata })
def("C_ChatInfo", {
	SendAddonMessage = SendAddonMessage,
	-- 3.3.5a delivers every prefix, so there is nothing to register.
	RegisterAddonMessagePrefix = function() return true end,
	IsAddonMessagePrefixRegistered = function() return true end,
})

-- ── GUIDs ───────────────────────────────────────────────────────────────────────────────────

-- "0xF130008F0C000123" to "Creature-0-0-0-0-36620-0000000123". A pet's 3.3.5a GUID carries its pet
-- number where 3.4.x has the creature id, so that one is read off the unit.
local guidKinds = { F13 = "Creature", F14 = "Pet", F15 = "Vehicle", F11 = "GameObject", F12 = "Transport" }
local guids = {}
local function guidOf(raw)
	if not raw then return raw end
	local guid = guids[raw]
	if guid then return guid end
	local hex = raw:match("^0x(%x+)$")
	if not hex or #hex ~= 16 then return raw end
	local kind, settled = guidKinds[hex:sub(1, 3):upper()], true
	if kind then
		local id = tonumber(hex:sub(5, 10), 16)
		if kind == "Pet" then
			local entry = N.entry(raw)
			id, settled = entry or id, entry ~= nil
		end
		guid = format("%s-0-0-0-0-%d-0000%s", kind, id, hex:sub(11):upper())
	elseif tonumber(hex, 16) == 0 then
		return raw == "0x0000000000000000" and "" or raw
	elseif hex:sub(1, 4) == "0000" then
		guid = "Player-1-" .. hex:sub(9):upper()
	elseif hex:sub(1, 3) == "400" or hex:sub(1, 3) == "470" then
		guid = "Item-1-0-" .. hex:sub(5):upper()
	else
		return raw
	end
	if settled then guids[raw] = guid end
	return guid
end
def("UnitGUID", function(unit) return guidOf(UnitGUID(unit)) end)
local function enemyList(found, still)
	if not found then return end
	for i = 1, #found do found[i] = guidOf(found[i]) end
	return found, still
end

-- No WoW client has this one. The GUIDs of the living enemies an area spell of `yards` around `unit`
-- (you by default) reaches, nearest first, then how many of them stand still. It reads positions, so
-- it needs no nameplates, combat log or range checks. Nil for a unit too far for the client to hold.
def("GetEnemiesInRange", function(yards, unit)
	local center = UnitGUID(unit or "player")
	if not center then return end
	return enemyList(N.enemies(center, yards))
end)

-- Neither has any WoW client these two. `spell` is an id, or the name of a spell you know.
local function spellNumber(spell)
	if type(spell) == "string" and not tonumber(spell) then spell = select(7, env.GetSpellInfo(spell)) end
	return spell and nativeID(tonumber(spell))
end
-- The yards of a spell's area on enemies with your talents, what it is measured from ("player",
-- "target" or "totem"), and whether it does damage. Nothing for a spell without such an area.
def("GetSpellArea", function(spell)
	local id = spellNumber(spell)
	if not id then return end
	local yards, center, damages = N.spell_area(id)
	if yards then return yards, center, damages end
end)
-- What `GetEnemiesInRange` returns, for the enemies `spell` would reach if you cast it at `unit`
-- (your target by default) now. Nothing for a spell without an area, or without the unit it needs.
def("GetSpellEnemies", function(spell, unit)
	local id = spellNumber(spell)
	if id then return enemyList(N.spell_enemies(id, UnitGUID(unit or "target"))) end
end)
def("GetPlayerInfoByGUID", function(guid)
	local low = guid and guid:match("^Player%-%d+%-(%x+)$")
	return GetPlayerInfoByGUID(low and ("0x00000000" .. low) or guid)
end)

-- ── Predicates ──────────────────────────────────────────────────────────────────────────────

-- 3.3.5a answers 1 or nil where 3.4.x answers true or false.
for name in ([[
	UnitExists UnitIsUnit UnitCanAttack UnitCanAssist UnitCanCooperate UnitIsDead UnitIsGhost
	UnitIsDeadOrGhost UnitIsCorpse UnitIsConnected UnitIsPlayer UnitIsFriend UnitIsEnemy UnitIsPVP
	UnitIsVisible UnitIsCharmed UnitIsTrivial UnitIsAFK UnitIsDND UnitIsInMyGuild
	UnitAffectingCombat UnitPlayerControlled UnitInParty UnitInBattleground UnitInVehicle
	UnitHasVehicleUI UnitUsingVehicle UnitOnTaxi InCombatLockdown
	IsMounted IsFlying IsFalling IsSwimming IsStealthed IsResting IsIndoors IsOutdoors IsInGuild
	IsFlyableArea HasPetUI PetCanBeAbandoned PetCanBeRenamed IsPetAttackActive IsEquippedItem
	IsEquippedItemType IsEquippableItem IsConsumableItem IsHelpfulItem IsHarmfulItem IsCurrentItem
	IsCurrentAction IsAutoRepeatAction IsAttackAction IsEquippedAction IsConsumableAction
	IsStackableAction HasAction IsHelpfulSpell IsHarmfulSpell IsAutoRepeatSpell IsAttackSpell
	IsPassiveSpell IsConsumableSpell IsAltKeyDown IsControlKeyDown IsShiftKeyDown IsModifierKeyDown
	IsLeftAltKeyDown IsRightAltKeyDown IsLeftControlKeyDown IsRightControlKeyDown
	IsLeftShiftKeyDown IsRightShiftKeyDown SpellIsTargeting CursorHasItem CursorHasSpell HasFocus
]]):gmatch("%S+") do
	local native = G[name]
	if type(native) == "function" then def(name, function(...) return flag((native(...))) end) end
end
local function twoFlags(native)
	return function(...) local a, b = native(...) return flag(a), flag(b) end
end
def("IsUsableAction", twoFlags(IsUsableAction))
def("IsUsableItem", twoFlags(IsUsableItem))
-- True, false, or nil where the range check does not apply; 3.3.5a says 1 or 0, and 0 is true to Lua.
for _, name in ipairs({ "IsItemInRange", "IsActionInRange" }) do
	local native = G[name]
	def(name, function(...)
		local near = native(...)
		if near == nil then return nil end
		return near == 1
	end)
end
def("IsInInstance", function() local inside, kind = IsInInstance() return flag(inside), kind end)
def("UnitDetailedThreatSituation", function(...)
	local tanking, status, scaled, raw, value = UnitDetailedThreatSituation(...)
	if status == nil and value == nil then return end
	return flag(tanking), status, scaled, raw, value
end)
def("UnitIsTapDenied", function(unit) return flag(UnitIsTapped(unit)) and not flag(UnitIsTappedByPlayer(unit)) end)
def("IsPlayerMoving", function() return (GetUnitSpeed("player") or 0) > 0 end)
def("UnitInPhase", function(unit) return flag(UnitIsVisible(unit)) end)

-- ── Units, classes, groups ──────────────────────────────────────────────────────────────────

local classIDs = {
	WARRIOR = 1, PALADIN = 2, HUNTER = 3, ROGUE = 4, PRIEST = 5, DEATHKNIGHT = 6, SHAMAN = 7,
	MAGE = 8, WARLOCK = 9, DRUID = 11,
}
local classFiles = {}
for file, id in pairs(classIDs) do classFiles[id] = file end
def("GetNumClasses", function() return 11 end)
def("GetClassInfo", function(id)
	local file = classFiles[id]
	if file then return LOCALIZED_CLASS_NAMES_MALE[file], file, id end
end)
def("UnitClass", function(unit)
	local name, file = UnitClass(unit)
	return name, file, classIDs[file]
end)
def("UnitClassBase", function(unit)
	local _, file = UnitClass(unit)
	return file, classIDs[file]
end)

local function IsInRaid() return GetNumRaidMembers() > 0 end
local function IsInGroup() return GetNumRaidMembers() > 0 or GetNumPartyMembers() > 0 end
def("IsInRaid", IsInRaid)
def("IsInGroup", IsInGroup)
def("GetNumSubgroupMembers", function() return GetNumPartyMembers() end)
def("GetNumGroupMembers", function()
	if IsInRaid() then return GetNumRaidMembers() end
	local party = GetNumPartyMembers()
	return party > 0 and party + 1 or 0
end)
def("UnitIsGroupLeader", function(unit) return flag(UnitIsPartyLeader(unit)) end)
-- WotLK has no level scaling.
def("UnitEffectiveLevel", function(unit) return UnitLevel(unit) end)
def("UnitGroupRolesAssigned", function(unit)
	local tank, healer, damage = UnitGroupRolesAssigned(unit)
	return tank and "TANK" or healer and "HEALER" or damage and "DAMAGER" or "NONE"
end)
def("UnitPower", function(unit, power, ...)
	if power == 14 then return UnitIsUnit(unit, "player") and GetComboPoints("player", "target") or 0 end
	return UnitPower(unit, power, ...)
end)
def("UnitPowerMax", function(unit, power, ...)
	if power == 14 then return 5 end
	return UnitPowerMax(unit, power, ...)
end)
-- 3.3.5a holds the current power's rate, and mana's; a power the player is not on has none.
-- 3.3.5a raises past the fourth slot; 3.4.x answers an empty one.
def("GetTotemInfo", function(slot)
	if slot < 1 or slot > 4 then return false, "", 0, 0, nil end
	local held, name, start, duration, icon = GetTotemInfo(slot)
	return flag(held), name, start, duration, iconID(icon)
end)
def("GetPowerRegenForPowerType", function(power)
	if power == 0 then return GetManaRegen() end
	if power == UnitPowerType("player") then return GetPowerRegen() end
	return 0, 0
end)
-- SpellShapeshiftForm.dbc's id of the current form, by the spell that takes it.
local formIDs = {
	[768] = 1, [33891] = 2, [783] = 3, [1066] = 4, [5487] = 5, [9634] = 8, [2645] = 16, [2457] = 17,
	[71] = 18, [2458] = 19, [40120] = 27, [15473] = 28, [33943] = 29, [24858] = 31,
}
def("GetShapeshiftFormID", function()
	local index = GetShapeshiftForm()
	return index and index > 0 and formIDs[N.form_spell(index) or 0] or nil
end)
-- The melee haste in force, buffs included: the weapon's own speed over the current one. A druid's
-- forms swing at their own speed, and bare hands at 2.0.
def("GetMeleeHaste", function()
	local speed = UnitAttackSpeed("player")
	if not speed or speed <= 0 then return 0 end
	local base
	if classIDs[select(2, UnitClass("player"))] == 11 then
		local form = env.GetShapeshiftFormID()
		base = form == 1 and 1 or (form == 5 or form == 8) and 2.5 or nil
	end
	local weapon = GetInventoryItemID("player", 16)
	base = base or weapon and N.item_delay(weapon) or 2
	return math.max((base / speed - 1) * 100, 0)
end)
def("HasVehicleActionBar", function() return flag(UnitHasVehicleUI("player")) end)
def("HasOverrideActionBar", function() return false end)

-- Wrath Classic numbers its raids 175 (10), 176 (25), 193 (10 heroic) and 194 (25 heroic).
local raidDifficulty = { 175, 176, 193, 194 }
-- 3.3.5a keeps one connection, so the home and world latencies are the same measure.
def("GetNetStats", function()
	local down, up, latency = GetNetStats()
	return down, up, latency, latency
end)
def("GetInstanceInfo", function()
	local name, kind, difficulty, difficultyName, players, dynamic, isDynamic = GetInstanceInfo()
	local id = 0
	if kind == "raid" then
		id = raidDifficulty[(difficulty or 1) + ((isDynamic and dynamic == 1 and difficulty < 3) and 2 or 0)] or 0
	elseif kind == "party" then
		id = difficulty or 1
	end
	-- NO DATA: the instance's map id and the group size are not among 3.3.5a's returns.
	return name, kind, id, difficultyName or "", players, dynamic, flag(isDynamic)
end)

-- ── Spells ──────────────────────────────────────────────────────────────────────────────────

local BOOK = BOOKTYPE_SPELL or "spell"

-- Auto Attack and Auto Shot show the weapon, which 3.3.5a does not know while addons load; an
-- addon that builds its list then needs the spell's own icon.
local unarmed = { [6603] = 135641, [75] = 132369 }

local function GetSpellInfo(...)
	local id, pet = N.spell(...)
	if not id then return end
	local name, _, icon, _, _, _, castTime, minRange, maxRange = spellInfo(id)
	icon = iconID(icon) or unarmed[id]
	if name then return name, nil, icon, castTime, minRange or 0, maxRange or 0, id, icon end
end
def("GetSpellInfo", GetSpellInfo)
def("GetSpellTexture", function(...)
	local _, _, icon = GetSpellInfo(...)
	if icon then return icon, icon end
end)
def("GetSpellSubtext", function(...)
	local id = N.spell(...)
	if id then return (select(2, spellInfo(id))) end
end)
def("GetSpellCooldown", function(spell, book)
	local start, duration, enabled
	if book == nil then
		if spell == nil then return end
		start, duration, enabled = GetSpellCooldown(nativeID(spell))
	else
		start, duration, enabled = GetSpellCooldown(spell, book)
	end
	if start then return start, duration, enabled, 1 end
end)
def("GetSpellLink", function(spell, book)
	if spell == nil then return end
	if book == nil then return GetSpellLink(nativeID(spell)) end
	return GetSpellLink(spell, book)
end)
def("IsUsableSpell", function(...)
	local id, pet = N.spell(...)
	if not id then return false, false end
	return N.usable(id, pet)
end)
def("IsCurrentSpell", function(...)
	local id = N.spell(...)
	return id and N.current(id) or false
end)
def("SpellHasRange", function(...)
	local id, pet = N.spell(...)
	return id and N.has_range(id, pet) or false
end)
def("IsSpellInRange", function(spell, book, unit)
	local id, pet
	if unit == nil then
		unit = book
		id, pet = N.spell(spell)
	else
		id, pet = N.spell(spell, book)
	end
	if id then return N.in_range(id, pet, unit) end
end)
def("GetSpellBaseCooldown", function(id) return N.base_cooldown(id) end)
-- No WotLK spell has charges, and 3.4.3 answers nothing for a spell without them.
def("GetSpellCharges", function() end)

local powerTokens = { [-2] = "HEALTH", [0] = "MANA", "RAGE", "FOCUS", "ENERGY", "HAPPINESS", "RUNES", "RUNIC_POWER" }
def("GetSpellPowerCost", function(...)
	local id = N.spell(...)
	if not id then return end
	local _, _, _, cost, funnel, power = spellInfo(id)
	if not cost then return end
	if power > 2147483647 then power = power - 4294967296 end
	local costs = {}
	if cost > 0 then
		costs[1] = {
			type = power, name = powerTokens[power], cost = funnel and 0 or cost, minCost = funnel and 0 or cost,
			costPercent = 0, costPerSec = funnel and cost or 0, requiredAuraID = 0, hasRequiredAura = false,
		}
	end
	return costs
end)

-- The spell book. `slots` maps a spell id to its slot, dropped when the book changes.
local slots
local function slotOf(id)
	if not slots then
		slots = {}
		local total = 0
		for tab = 1, GetNumSpellTabs() do
			local _, _, offset, count = GetSpellTabInfo(tab)
			total = math.max(total, offset + count)
		end
		for slot = 1, total do
			local spell = N.spell(slot, BOOK)
			if spell and not slots[spell] then slots[spell] = slot end
		end
	end
	return slots[id]
end
def("FindSpellBookSlotBySpellID", slotOf)
def("GetSpellBookItemName", function(slot, book)
	if not tonumber(slot) then slot = slotOf((N.spell(slot))) end
	local id = slot and N.spell(slot, book or BOOK)
	if not id then return end
	local name, rank = spellInfo(id)
	return name, rank, id
end)
def("GetSpellBookItemInfo", function(slot, book)
	local id
	if tonumber(slot) then id = N.spell(slot, book or BOOK) else id = N.spell(slot) end
	if id then return (book == "pet") and "PETACTION" or "SPELL", id end
end)
def("GetSpellCount", function(spell, book)
	if book == nil and tonumber(spell) then
		local slot = slotOf(tonumber(spell))
		return slot and GetSpellCount(slot, BOOK) or 0
	end
	return GetSpellCount(spell, book) or 0
end)

-- A talent's spell counts as the player's whether or not the server also lists it as learned.
local talents
local function talentSpells()
	if not talents then
		talents = {}
		for tab = 1, GetNumTalentTabs() do
			for index = 1, GetNumTalents(tab) do
				local _, _, _, _, rank = GetTalentInfo(tab, index)
				local id = rank and rank > 0 and tonumber((GetTalentLink(tab, index) or ""):match("talent:(%d+)"))
				local spell = id and N.talent_spell(id, rank - 1)
				if spell then talents[spell] = true end
			end
		end
	end
	return talents
end
local function IsPlayerSpell(id)
	id = tonumber(id)
	return id ~= nil and (N.known(id) or talentSpells()[id] == true)
end
local function IsSpellKnown(id, pet)
	if pet then return flag(G.IsSpellKnown(id, true)) end
	return N.known(id)
end
def("IsPlayerSpell", IsPlayerSpell)
def("IsSpellKnown", IsSpellKnown)
def("IsSpellKnownOrOverridesKnown", IsSpellKnown)

def("GetActionInfo", function(slot)
	local kind, id, book, spell = GetActionInfo(slot)
	if kind == "spell" then return kind, classicID(spell), book end
	return kind, id, book, spell
end)
def("GetMacroSpell", function(macro)
	local name, rank = GetMacroSpell(macro)
	if name then return (N.spell(name, rank)) end
end)
def("GetItemSpell", function(item)
	local name = GetItemSpell(item)
	if name then return name, N.item_spell(item) end
end)
def("GetShapeshiftFormInfo", function(index)
	local icon, name, active, castable = GetShapeshiftFormInfo(index)
	if icon or name then return iconID(icon), flag(active), flag(castable), N.form_spell(index) end
end)

local function castGUID(spell, id) return format("Cast-3-0-0-0-%d-%010X", spell or 0, id or 0) end
def("UnitCastingInfo", function(unit)
	local name, _, text, icon, start, finish, trade, id, locked = UnitCastingInfo(unit)
	if not name then return end
	local spell = N.cast_spell(unit, false)
	return name, text, iconID(icon), start, finish, trade, castGUID(spell, id), locked, spell
end)
def("UnitChannelInfo", function(unit)
	local name, _, text, icon, start, finish, trade, locked = UnitChannelInfo(unit)
	if name then return name, text, iconID(icon), start, finish, trade, locked, N.cast_spell(unit, true) end
end)
def("CastingInfo", function() return env.UnitCastingInfo("player") end)
def("ChannelInfo", function() return env.UnitChannelInfo("player") end)

-- Loss of control, read off the harmful auras and the school lockouts. A type's priority and
-- English text; 3.3.5a has none of these strings. displayType 2 is "full duration".
-- NO DATA: auraInstanceID; the client's own priority table, so these ranks are a choice.
local controls = {}
for priority, list in pairs({
	[6] = "POSSESS=Possessed CHARM=Charmed",
	[5] = "STUN=Stunned STUN_MECHANIC=Stunned FEAR=Feared FEAR_MECHANIC=Feared HORROR=Horrified TURN_UNDEAD=Feared CONFUSE=Confused DISORIENT=Disoriented INCAPACITATE=Incapacitated POLYMORPH=Polymorphed SLEEP=Asleep SAP=Sapped SHACKLE_UNDEAD=Shackled FREEZE=Frozen BANISH=Banished CYCLONE=Cycloned",
	[4] = "PACIFYSILENCE=Disabled SCHOOL_INTERRUPT=Interrupted",
	[3] = "SILENCE=Silenced",
	[2] = "PACIFY=Pacified DISARM=Disarmed",
	[1] = "ROOT=Rooted",
}) do
	for kind, text in list:gmatch("(%S+)=(%S+)") do controls[kind] = { priority, text } end
end
local function loss(kind, spell, icon, start, duration, school)
	local info = controls[kind]
	-- Cyclone is a banish the client words by its spell.
	local key = "LOSS_OF_CONTROL_DISPLAY_" .. (spell == 33786 and "CYCLONE" or kind)
	return {
		locType = kind, spellID = spell, iconTexture = iconID(icon), lockoutSchool = school or 0,
		displayText = G[key] or (spell == 33786 and "Cycloned" or info[2]), priority = info[1], displayType = 2,
		startTime = start, duration = duration, timeRemaining = start and math.max(start + duration - GetTime(), 0),
	}
end
local function before(a, b)
	if a.priority ~= b.priority then return a.priority > b.priority end
	local left, right = a.timeRemaining or math.huge, b.timeRemaining or math.huge
	if left ~= right then return left > right end
	return a.spellID < b.spellID
end
local function losses(unit)
	local list = {}
	for i = 1, 40 do
		local name, _, icon, _, _, duration, expires, _, _, _, id = G.UnitDebuff(unit, i)
		if not name then break end
		local kind = N.control(id or 0)
		if kind then
			local timed = duration and duration > 0
			list[#list + 1] = loss(kind, id, icon, timed and expires - duration or nil, timed and duration or nil)
		end
	end
	if UnitIsUnit(unit, "player") then
		for _, l in ipairs(N.lockouts()) do
			if l.start + l.duration > GetTime() then
				local _, _, icon = spellInfo(l.spell)
				list[#list + 1] = loss("SCHOOL_INTERRUPT", l.spell, icon, l.start, l.duration, l.school)
			end
		end
	end
	table.sort(list, before)
	return list
end
def("C_LossOfControl", {
	GetActiveLossOfControlData = function(index) return losses("player")[index] end,
	GetActiveLossOfControlDataCount = function() return #losses("player") end,
	GetActiveLossOfControlDataByUnit = function(unit, index) return losses(unit)[index] end,
	GetActiveLossOfControlDataCountByUnit = function(unit) return #losses(unit) end,
})

-- ── Auras ───────────────────────────────────────────────────────────────────────────────────

local function aura(name, _, icon, count, kind, duration, expires, caster, stealable, _, id)
	if not name then return end
	id = classicID(id)
	return name, iconID(icon), count, kind, duration, expires, caster, flag(stealable), false, id,
		N.known(id or 0), caster ~= nil and caster:sub(1, 4) == "boss",
		caster ~= nil and flag(UnitPlayerControlled(caster)), false, 1
end
for _, verb in ipairs({ "UnitAura", "UnitBuff", "UnitDebuff" }) do
	local native = G[verb]
	def(verb, function(unit, index, filter)
		-- The Maw's powers are a later expansion's list, empty here.
		if filter and filter:find("MAW", 1, true) then return end
		return aura(native(unit, index, filter))
	end)
end
-- ── Frames ──────────────────────────────────────────────────────────────────────────────────

-- Widget methods 3.3.5a lacks. They only add names, so they sit on the shared method tables.
local function noop() end
local function extend(object, methods)
	local own = getmetatable(object).__index
	for name, method in pairs(methods) do
		if own[name] == nil then own[name] = method end
	end
end
local function SetShown(self, shown) if shown then self:Show() else self:Hide() end end

local nativeCreateFrame = CreateFrame
local hub = nativeCreateFrame("Frame")
local texture, text = hub:CreateTexture(), hub:CreateFontString()
local animations = hub:CreateAnimationGroup()
-- NO DATA behind the no-ops: masks, atlases, draw rounding and flip books have no 3.3.5a renderer.
extend(hub, {
	SetShown = SetShown,
	SetResizeBounds = function(self, minW, minH, maxW, maxH)
		self:SetMinResize(minW or 0, minH or 0)
		if maxW then self:SetMaxResize(maxW, maxH or 0) end
	end,
	CreateMaskTexture = function(self, ...) local t = self:CreateTexture(...) t:Hide() return t end,
	SetPropagateKeyboardInput = noop, SetIgnoreParentScale = noop, SetIgnoreParentAlpha = noop,
	SetFixedFrameStrata = noop, SetFixedFrameLevel = noop, SetClipsChildren = noop,
	SetMouseClickEnabled = noop, SetMouseMotionEnabled = noop,
	IsForbidden = function() return false end,
	IsAnchoringRestricted = function() return false end,
	IsMouseMotionFocus = function(self) return GetMouseFocus() == self end,
})
extend(texture, {
	SetShown = SetShown,
	SetColorTexture = function(self, r, g, b, a) self:SetTexture(r, g, b, a or 1) end,
	SetAtlas = noop, SetMask = noop, AddMaskTexture = noop, GetNumMaskTextures = function() return 0 end, RemoveMaskTexture = noop,
	SetSnapToPixelGrid = noop, SetTexelSnappingBias = noop, SetVertexOffset = noop,
	SetIgnoreParentScale = noop, SetIgnoreParentAlpha = noop,
})
extend(text, {
	SetShown = SetShown, SetMaxLines = noop,
	GetUnboundedStringWidth = function(self) return self:GetStringWidth() end,
	GetWrappedWidth = function(self) return math.min(self:GetStringWidth(), self:GetWidth()) end,
	SetIgnoreParentScale = noop, SetIgnoreParentAlpha = noop,
})
local function SetEnabled(self, on) if on then self:Enable() else self:Disable() end end
extend(nativeCreateFrame("Button"), {
	SetEnabled = SetEnabled, SetNormalAtlas = noop, SetPushedAtlas = noop, SetHighlightAtlas = noop,
	SetDisabledAtlas = noop,
})
extend(nativeCreateFrame("Cooldown"), {
	Clear = function(self) self:SetCooldown(0, 0) end,
	GetCooldownTimes = function(self) return N.cooldown(self) end,
	GetCooldownDuration = function(self) return (select(2, N.cooldown(self))) end,
	SetDrawBling = noop, SetDrawSwipe = noop, SetSwipeColor = noop, SetSwipeTexture = noop,
	SetEdgeTexture = noop, SetHideCountdownNumbers = noop, SetUseCircularEdge = noop,
})
extend(nativeCreateFrame("Slider"), { SetObeyStepOnDrag = noop, SetEnabled = SetEnabled })
extend(animations, { SetToFinalAlpha = noop })
-- 3.3.5a fades by a change from the current alpha, 3.4.x between two alphas.
local fades = setmetatable({}, { __mode = "k" })
local function fade(key)
	return function(self, value)
		local f = fades[self] or { from = 0, to = 0 }
		fades[self], f[key] = f, value
		self:SetChange(f.to - f.from)
	end
end
extend(animations:CreateAnimation("Alpha"), {
	SetFromAlpha = fade("from"), SetToAlpha = fade("to"), SetTarget = noop, SetChildKey = noop,
})
extend(animations:CreateAnimation("Animation"), {
	SetFlipBookRows = noop, SetFlipBookColumns = noop, SetFlipBookFrames = noop,
	SetFlipBookFrameWidth = noop, SetFlipBookFrameHeight = noop, SetTarget = noop, SetChildKey = noop,
})
extend(GameTooltip, {
	SetSpellByID = function(self, id) self:SetHyperlink("spell:" .. id) end,
	SetItemByID = function(self, id) self:SetHyperlink("item:" .. id) end,
})

-- Frames 3.4.x renamed.
for i = 1, 10 do def("StanceButton" .. i, G["ShapeshiftButton" .. i]) end
for i = 1, 6 do def("OverrideActionBarButton" .. i, G["VehicleMenuBarActionButton" .. i]) end

local function GetPhysicalScreenSize()
	local size = select(GetCurrentResolution(), GetScreenResolutions())
	local width, height = (size or GetCVar("gxResolution") or ""):match("(%d+)x(%d+)")
	return tonumber(width) or 1024, tonumber(height) or 768
end
def("GetPhysicalScreenSize", GetPhysicalScreenSize)
local PixelUtil = {}
function PixelUtil.GetPixelToUIUnitFactor() return 768 / (select(2, GetPhysicalScreenSize())) end
function PixelUtil.GetNearestPixelSize(size, scale, minPixels)
	if size == 0 and (not minPixels or minPixels == 0) then return 0 end
	local factor = PixelUtil.GetPixelToUIUnitFactor()
	local pixels = env.Round(size * scale / factor)
	if minPixels then
		if size < 0 then pixels = math.min(pixels, -minPixels) else pixels = math.max(pixels, minPixels) end
	end
	return pixels * factor / scale
end
function PixelUtil.SetWidth(region, width, min) region:SetWidth(PixelUtil.GetNearestPixelSize(width, region:GetEffectiveScale(), min)) end
function PixelUtil.SetHeight(region, height, min) region:SetHeight(PixelUtil.GetNearestPixelSize(height, region:GetEffectiveScale(), min)) end
function PixelUtil.SetSize(region, width, height, minW, minH)
	PixelUtil.SetWidth(region, width, minW)
	PixelUtil.SetHeight(region, height, minH)
end
function PixelUtil.SetPoint(region, point, to, toPoint, x, y, minX, minY)
	local scale = region:GetEffectiveScale()
	region:SetPoint(point, to, toPoint, PixelUtil.GetNearestPixelSize(x, scale, minX), PixelUtil.GetNearestPixelSize(y, scale, minY))
end
def("PixelUtil", PixelUtil)

-- ── Timers ──────────────────────────────────────────────────────────────────────────────────

local timers, due = {}, {}
local function schedule(seconds, func, timer) timers[#timers + 1] = { GetTime() + (seconds or 0), func, timer } end
local function run(func, ...) xpcallArgs(func, report, ...) end
local function runTimers(now)
	if #timers == 0 then return end
	-- Taken out first: a timer set by a timer waits for the next frame.
	local kept = {}
	for _, t in ipairs(timers) do
		if t[1] <= now then due[#due + 1] = t else kept[#kept + 1] = t end
	end
	timers = kept
	local batch = due
	due = {}
	for _, t in ipairs(batch) do run(t[2], t[3]) end
end
local TickerMixin = {}
function TickerMixin:Cancel() self.cancelled = true end
function TickerMixin:IsCancelled() return self.cancelled == true end
local function NewTicker(seconds, func, iterations)
	local ticker = Mixin({ left = iterations }, TickerMixin)
	local function tick()
		if ticker.cancelled then return end
		if ticker.left then
			ticker.left = ticker.left - 1
			if ticker.left <= 0 then ticker.cancelled = true end
		end
		if not ticker.cancelled then schedule(seconds, tick) end
		func(ticker)
	end
	schedule(seconds, tick)
	return ticker
end
def("C_Timer", {
	After = function(seconds, func) schedule(seconds, func) end,
	NewTicker = NewTicker,
	NewTimer = function(seconds, func) return NewTicker(seconds, func, 1) end,
})

-- ── Events ──────────────────────────────────────────────────────────────────────────────────

-- The 3.3.5a events behind a 3.4.x one.
local power = { "UNIT_MANA", "UNIT_RAGE", "UNIT_FOCUS", "UNIT_ENERGY", "UNIT_HAPPINESS", "UNIT_RUNIC_POWER", "UNIT_COMBO_POINTS" }
local maxPower = { "UNIT_MAXMANA", "UNIT_MAXRAGE", "UNIT_MAXFOCUS", "UNIT_MAXENERGY", "UNIT_MAXHAPPINESS", "UNIT_MAXRUNIC_POWER" }
local sources = {
	UNIT_POWER_UPDATE = power, UNIT_POWER_FREQUENT = power, UNIT_MAXPOWER = maxPower,
	GROUP_ROSTER_UPDATE = { "PARTY_MEMBERS_CHANGED", "RAID_ROSTER_UPDATE" },
}
-- Raised here, by `hub`.
local raised = {
	PLAYER_STARTED_MOVING = true, PLAYER_STOPPED_MOVING = true, GET_ITEM_INFO_RECEIVED = true,
	SPELL_DATA_LOAD_RESULT = true, ITEM_DATA_LOAD_RESULT = true,
	LOSS_OF_CONTROL_ADDED = true, LOSS_OF_CONTROL_UPDATE = true,
}
local outcomes = {}
for modern, list in pairs(sources) do
	for _, native in ipairs(list) do
		outcomes[native] = outcomes[native] or {}
		tinsert(outcomes[native], modern)
	end
end

-- A 3.3.5a event's arguments in 3.4.x's shape.
local shapes = {}
for _, list in ipairs({ power, maxPower }) do
	for _, native in ipairs(list) do
		local token = native:gsub("^UNIT_MAX", ""):gsub("^UNIT_", "")
		shapes[native] = function(unit) return unit or "player", token end
	end
end
for _, name in ipairs({ "START", "STOP", "FAILED", "FAILED_QUIET", "INTERRUPTED", "DELAYED", "SUCCEEDED" }) do
	shapes["UNIT_SPELLCAST_" .. name] = function(unit, _, _, id)
		local spell = N.event_spell()
		return unit, castGUID(spell, id), spell
	end
end
for _, name in ipairs({ "START", "STOP", "UPDATE" }) do
	shapes["UNIT_SPELLCAST_CHANNEL_" .. name] = function(unit) return unit, nil, N.event_spell() end
end
shapes.UNIT_SPELLCAST_SENT = function(unit, _, _, target)
	local spell = N.event_spell()
	return unit, target, castGUID(spell, 0), spell
end
-- 3.4.x names a sender with the realm, the player's own included.
shapes.CHAT_MSG_ADDON = function(prefix, message, channel, sender, ...)
	if sender and sender ~= "" and not sender:find("-", 1, true) then
		sender = sender .. "-" .. env.GetNormalizedRealmName()
	end
	return prefix, message, channel, sender, ...
end
shapes.UI_ERROR_MESSAGE = function(message) return 0, message end
shapes.UI_INFO_MESSAGE = function(message) return 0, message end
-- A login and a reload each start a fresh Lua state, whose first entry is one of the two and a
-- later one, a zone change, neither.
local entries = 0
shapes.PLAYER_ENTERING_WORLD = function()
	local first, reload = entries <= 1, N.reloading()
	return first and not reload, first and reload
end

-- The combat log. 3.4.x raises the event bare and answers the entry to a call, with a hidden-caster
-- flag and each side's raid mark, which 3.3.5a packs into the unit flags' bits 20 to 27.
local log, logCount, logShaped, offHand = {}, 0, {}, false
local function keep(...)
	logCount = select("#", ...)
	for i = 1, logCount do log[i] = (select(i, ...)) end
	logShaped.n, offHand = nil, N.event_off_hand()
end
local function side(flags)
	local marks = floor((flags or 0) / 0x100000) % 0x100
	return (flags or 0) - marks * 0x100000, marks
end
local swing = { SWING_DAMAGE = 9, SWING_MISSED = 9, SWING_DAMAGE_LANDED = 9 }
local function shapeLog()
	local out = logShaped
	for i = #out, 1, -1 do out[i] = nil end
	for i = 1, 32 do out[i] = nil end
	local sub = log[2] or ""
	out[1], out[2], out[3] = log[1], sub, false
	out[4], out[5] = guidOf(log[3]), log[4]
	out[6], out[7] = side(log[5])
	out[8], out[9] = guidOf(log[6]), log[7]
	out[10], out[11] = side(log[8])
	for i = 9, logCount do out[i + 3] = log[i] end
	local n = logCount + 3
	-- `at` is the suffix's first value, past the spell or environment prefix.
	local at = 15
	if swing[sub] then at = 12
	elseif sub:sub(1, 13) == "ENVIRONMENTAL" then at = 13
	else out[12] = classicID(out[12]) end
	if sub:sub(-7) == "_DAMAGE" or sub == "DAMAGE_SHIELD" or sub == "DAMAGE_SPLIT" then
		for i = at + 6, at + 8 do out[i] = flag(out[i]) end
		out[at + 9] = offHand
		n = at + 9
	elseif sub:sub(-7) == "_MISSED" then
		out[at + 2], out[at + 1], out[at + 3] = out[at + 1], offHand, false
		n = at + 3
	elseif sub:sub(-5) == "_HEAL" then
		out[at + 3] = flag(out[at + 3])
		n = at + 3
	elseif sub:sub(-9) == "_ENERGIZE" then
		out[at + 2], out[at + 1] = out[at + 1], 0
		n = at + 2
	end
	out.n = n
end
def("CombatLogGetCurrentEventInfo", function()
	if logCount == 0 then return end
	if not logShaped.n then shapeLog() end
	return unpack(logShaped, 1, logShaped.n)
end)
for _, name in ipairs({ "COMBAT_LOG_EVENT", "COMBAT_LOG_EVENT_UNFILTERED" }) do
	shapes[name] = function(...) keep(...) end
end

-- A frame's Classic side: its OnEvent handler and the events it asked for, each true or a set of
-- the units it is limited to.
local frames = setmetatable({}, { __mode = "k" })
local listeners = setmetatable({}, { __mode = "k" })
local natives = getmetatable(hub).__index

local function deliver(frame, state, event, unit, ...)
	local wanted = state.events[event] or state.all
	if not wanted or not state.handler then return end
	if wanted ~= true and not wanted[unit] then return end
	return state.handler(frame, event, unit, ...)
end
local function deliverNone(frame, state, event)
	if (state.events[event] or state.all) and state.handler then return state.handler(frame, event) end
end
local function onEvent(frame, event, ...)
	local state = frames[frame]
	if not state then return end
	local shape, modern = shapes[event], outcomes[event]
	if modern then
		for _, name in ipairs(modern) do
			if shape then deliver(frame, state, name, shape(...)) else deliver(frame, state, name, ...) end
		end
	end
	if event == "COMBAT_LOG_EVENT_UNFILTERED" or event == "COMBAT_LOG_EVENT" then
		shape(...)
		return deliverNone(frame, state, event)
	end
	if shape then return deliver(frame, state, event, shape(...)) end
	if select("#", ...) == 0 then return deliverNone(frame, state, event) end
	return deliver(frame, state, event, ...)
end
local function raise(event, ...)
	for frame in pairs(listeners) do
		local state = frames[frame]
		if state and state.events[event] and state.handler then run(state.handler, frame, event, ...) end
	end
end

local FrameEvents = {}
local function listen(self, event, wanted)
	local state = frames[self]
	state.events[event] = wanted
	if raised[event] then
		listeners[self] = true
		return true
	end
	for _, native in ipairs(sources[event] or { event }) do state.register(self, native) end
	return true
end
function FrameEvents:RegisterEvent(event) return listen(self, event, true) end
function FrameEvents:RegisterUnitEvent(event, ...)
	local units = {}
	for i = 1, select("#", ...) do
		local unit = select(i, ...)
		if unit then units[unit] = true end
	end
	return listen(self, event, next(units) and units or true)
end
function FrameEvents:UnregisterEvent(event)
	local state = frames[self]
	if state.events[event] == nil then return false end
	state.events[event] = nil
	if raised[event] then return true end
	for _, native in ipairs(sources[event] or { event }) do
		local needed = state.events[native] ~= nil
		for _, modern in ipairs(outcomes[native] or {}) do needed = needed or state.events[modern] ~= nil end
		if not needed then natives.UnregisterEvent(self, native) end
	end
	return true
end
function FrameEvents:RegisterAllEvents()
	frames[self].all = true
	natives.RegisterAllEvents(self)
end
function FrameEvents:UnregisterAllEvents()
	local state = frames[self]
	state.events, state.all, listeners[self] = {}, nil, nil
	natives.UnregisterAllEvents(self)
end
function FrameEvents:IsEventRegistered(event)
	local wanted = frames[self].events[event]
	return wanted ~= nil or frames[self].all == true
end
-- 3.4.x turns a frame's mouse or wheel on as it is given a handler for it.
local inputs = {
	onenter = "EnableMouse", onleave = "EnableMouse", onmousedown = "EnableMouse", onmouseup = "EnableMouse",
	onmousewheel = "EnableMouseWheel",
}
function FrameEvents:SetScript(script, handler)
	if type(script) ~= "string" or script:lower() ~= "onevent" then
		natives.SetScript(self, script, handler)
		local enable = handler and type(script) == "string" and inputs[script:lower()]
		if enable then self[enable](self, true) end
		return
	end
	frames[self].handler = handler
	return natives.SetScript(self, script, handler and onEvent or nil)
end
function FrameEvents:GetScript(script)
	if type(script) ~= "string" or script:lower() ~= "onevent" then return natives.GetScript(self, script) end
	return frames[self].handler
end
function FrameEvents:HookScript(script, hook)
	if type(script) ~= "string" or script:lower() ~= "onevent" then return natives.HookScript(self, script, hook) end
	local state = frames[self]
	local before = state.handler
	if not before then return self:SetScript(script, hook) end
	state.handler = function(...) before(...) hook(...) end
end

-- What this `CreateFrame` does to a new frame, which the XML loader also does to the frames it
-- makes for a Classic addon.
local function adopt(frame)
	if frames[frame] then return end
	frames[frame] = { events = {}, register = natives.RegisterEvent }
	N.classic_frame(frame)
	for method, func in pairs(FrameEvents) do frame[method] = func end
end
N.adopter(adopt)

-- Templates 3.3.5a does not ship. Its frames take a backdrop without BackdropTemplate.
local templates = {
	BackdropTemplate = noop,
	DialogBorderOpaqueTemplate = function(frame)
		frame:SetAllPoints()
		frame:SetBackdrop({
			bgFile = "Interface\\DialogFrame\\UI-DialogBox-Background-Dark",
			edgeFile = "Interface\\DialogFrame\\UI-DialogBox-Border",
			tile = true, tileSize = 32, edgeSize = 32, insets = { left = 11, right = 11, top = 11, bottom = 11 },
		})
	end,
}
-- Every 3.3.5a frame carries the backdrop methods this mixin brings in 3.4.x.
def("BackdropTemplateMixin", {})
def("CreateFrame", function(kind, name, parent, template, id)
	local dress
	if type(template) == "string" then
		local kept = {}
		for one in template:gmatch("[^%s,]+") do
			if templates[one] then
				dress = dress or {}
				dress[#dress + 1] = templates[one]
			else
				kept[#kept + 1] = one
			end
		end
		template = #kept > 0 and table.concat(kept, ", ") or nil
	end
	local frame = nativeCreateFrame(kind, name, parent, template, id)
	adopt(frame)
	if dress then for _, func in ipairs(dress) do func(frame) end end
	return frame
end)

-- ── Items ───────────────────────────────────────────────────────────────────────────────────

-- 3.4.x asks the server for an item it does not hold and raises GET_ITEM_INFO_RECEIVED when the
-- answer is in; 3.3.5a asks only through a tooltip.
local asked, queue, waiting = {}, {}, {}
local asker
local function itemID(item)
	if type(item) == "number" then return item end
	if type(item) == "string" then return tonumber(item) or tonumber(item:match("item:(%d+)")) end
end
local function ask(item)
	local id = itemID(item)
	if id and id > 0 and not asked[id] then
		asked[id] = true
		queue[#queue + 1] = id
	end
end
local function askItems(now)
	for _ = 1, math.min(#queue, 10) do
		local id = tremove(queue, 1)
		if not asker then
			asker = nativeCreateFrame("GameTooltip", "BenillaClassicItemQuery", nil, "GameTooltipTemplate")
			asker:SetOwner(UIParent, "ANCHOR_NONE")
		end
		asker:SetHyperlink("item:" .. id)
		waiting[id] = now + 10
	end
	for id, deadline in pairs(waiting) do
		if GetItemInfo(id) then
			waiting[id] = nil
			raise("GET_ITEM_INFO_RECEIVED", id, true)
		elseif now > deadline then
			waiting[id] = nil
			raise("GET_ITEM_INFO_RECEIVED", id, nil)
		end
	end
end
def("GetItemInfo", function(item)
	if item == nil then return end
	local name, link, quality, level, minLevel, kind, subKind, stack, slot, icon, price = GetItemInfo(item)
	if name then return name, link, quality, level, minLevel, kind, subKind, stack, slot, iconID(icon), price end
	ask(item)
end)

for _, name in ipairs({ "GetItemIcon", "GetInventoryItemTexture", "GetActionTexture" }) do
	local native = G[name]
	def(name, function(...) return iconID((native(...))) end)
end
local function secondIcon(native)
	return function(...)
		local name, icon = native(...)
		return name, iconID(icon), select(3, native(...))
	end
end
for _, name in ipairs({ "GetSpellTabInfo", "GetTalentTabInfo", "GetTalentInfo", "GetMacroInfo" }) do
	def(name, secondIcon(G[name]))
end

local ItemLocationMixin = {}
function ItemLocationMixin:Clear() self.bagID, self.slotIndex, self.equipmentSlotIndex = nil, nil, nil end
function ItemLocationMixin:SetBagAndSlot(bag, slot) self:Clear() self.bagID, self.slotIndex = bag, slot end
function ItemLocationMixin:GetBagAndSlot() return self.bagID, self.slotIndex end
function ItemLocationMixin:SetEquipmentSlot(slot) self:Clear() self.equipmentSlotIndex = slot end
function ItemLocationMixin:GetEquipmentSlot() return self.equipmentSlotIndex end
function ItemLocationMixin:IsEquipmentSlot() return self.equipmentSlotIndex ~= nil end
function ItemLocationMixin:IsBagAndSlot() return self.bagID ~= nil and self.slotIndex ~= nil end
function ItemLocationMixin:HasAnyLocation() return self:IsEquipmentSlot() or self:IsBagAndSlot() end
local function itemAt(location)
	if location.equipmentSlotIndex then return GetInventoryItemID("player", location.equipmentSlotIndex) end
	if location.bagID then return GetContainerItemID(location.bagID, location.slotIndex) end
end
function ItemLocationMixin:IsValid() return itemAt(self) ~= nil end
def("ItemLocationMixin", ItemLocationMixin)
def("ItemLocation", {
	CreateEmpty = function() return CreateFromMixins(ItemLocationMixin) end,
	CreateFromBagAndSlot = function(_, bag, slot)
		local at = CreateFromMixins(ItemLocationMixin) at:SetBagAndSlot(bag, slot) return at
	end,
	CreateFromEquipmentSlot = function(_, slot)
		local at = CreateFromMixins(ItemLocationMixin) at:SetEquipmentSlot(slot) return at
	end,
})
def("C_Item", {
	DoesItemExist = function(at) return itemAt(at) ~= nil end,
	GetItemID = itemAt,
	IsItemDataCachedByID = function(id) return GetItemInfo(id) ~= nil end,
	RequestLoadItemDataByID = ask,
	DoesItemExistByID = function(id) return GetItemIcon(id) ~= nil end,
})

local ItemMixin = {}
local loads = {}
function ItemMixin:SetItemID(id) self.itemID = id end
function ItemMixin:SetItemLink(link) self.itemLink, self.itemID = link, itemID(link) end
function ItemMixin:GetItemID() return self.itemID end
function ItemMixin:GetItemName() return (env.GetItemInfo(self.itemID)) end
function ItemMixin:GetItemLink() return self.itemLink or (select(2, env.GetItemInfo(self.itemID))) end
function ItemMixin:GetItemQuality() return (select(3, env.GetItemInfo(self.itemID))) end
function ItemMixin:GetItemIcon() return iconID(GetItemIcon(self.itemID)) end
function ItemMixin:GetCurrentItemLevel() return (select(4, env.GetItemInfo(self.itemID))) end
-- 3.4.x also calls an id no item has empty; GetItemIcon reads the client's own item table.
function ItemMixin:IsItemEmpty() return not self.itemID or GetItemIcon(self.itemID) == nil end
function ItemMixin:IsItemDataCached() return self.itemID ~= nil and GetItemInfo(self.itemID) ~= nil end
function ItemMixin:ContinueOnItemLoad(func)
	if type(func) ~= "function" or self:IsItemEmpty() then error("Usage: NonEmptyItem:ContinueOnLoad(callbackFunction)", 2) end
	if self:IsItemDataCached() then return run(func) end
	local id = self.itemID
	loads[id] = loads[id] or {}
	tinsert(loads[id], func)
	ask(id)
end
def("ItemMixin", ItemMixin)
def("Item", {
	CreateFromItemID = function(_, id) return CreateFromMixins(ItemMixin, { itemID = id }) end,
	CreateFromItemLink = function(_, link) return CreateFromMixins(ItemMixin, { itemLink = link, itemID = itemID(link) }) end,
	CreateFromEquipmentSlot = function(_, slot) return CreateFromMixins(ItemMixin, { itemID = GetInventoryItemID("player", slot) }) end,
	CreateFromBagAndSlot = function(_, bag, slot) return CreateFromMixins(ItemMixin, { itemID = GetContainerItemID(bag, slot) }) end,
})

local SpellMixin = {}
function SpellMixin:SetSpellID(id) self.spellID = id end
function SpellMixin:GetSpellID() return self.spellID end
function SpellMixin:GetSpellName() return (env.GetSpellInfo(self.spellID)) end
function SpellMixin:GetSpellSubtext() return env.GetSpellSubtext(self.spellID) end
function SpellMixin:GetSpellTexture() return (env.GetSpellTexture(self.spellID)) end
function SpellMixin:GetSpellDescription() return env.GetSpellDescription(self.spellID) end
function SpellMixin:IsSpellEmpty() return not self.spellID or spellInfo(self.spellID) == nil end
function SpellMixin:IsSpellDataCached() return not self:IsSpellEmpty() end
function SpellMixin:ContinueOnSpellLoad(func)
	if type(func) ~= "function" or self:IsSpellEmpty() then error("Usage: NonEmptySpell:ContinueOnSpellLoad(callbackFunction)", 2) end
	run(func)
end
def("SpellMixin", SpellMixin)
def("Spell", { CreateFromSpellID = function(_, id) return CreateFromMixins(SpellMixin, { spellID = id }) end })

def("C_Container", {
	GetItemCooldown = GetItemCooldown,
	GetContainerNumSlots = GetContainerNumSlots, GetContainerNumFreeSlots = GetContainerNumFreeSlots,
	GetContainerItemID = GetContainerItemID, GetContainerItemLink = GetContainerItemLink,
	GetContainerItemCooldown = GetContainerItemCooldown, UseContainerItem = UseContainerItem,
	PickupContainerItem = PickupContainerItem,
	GetContainerItemInfo = function(bag, slot)
		local icon, count, locked, quality, readable, lootable, link = GetContainerItemInfo(bag, slot)
		if not icon then return end
		return {
			iconFileID = iconID(icon), stackCount = count, isLocked = flag(locked), quality = quality,
			isReadable = flag(readable), hasLoot = flag(lootable), hyperlink = link,
			itemID = GetContainerItemID(bag, slot),
		}
	end,
})

-- Azerite is a later expansion's: 3.4.3 has the calls, and no item answers them.
local function nobody() return false end
def("C_AzeriteEmpoweredItem", {
	IsAzeriteEmpoweredItem = nobody, IsAzeriteEmpoweredItemByID = nobody, IsPowerSelected = nobody,
	GetAllTierInfo = function() return {} end, GetAllTierInfoByItemID = function() return {} end,
	GetPowerInfo = noop,
})
def("C_AzeriteItem", { IsAzeriteItemEnabled = nobody, IsAzeriteItem = nobody, HasActiveAzeriteItem = nobody, FindActiveAzeriteItem = noop })
def("C_AzeriteEssence", { GetMilestoneEssence = noop, GetEssenceInfo = noop, GetMilestones = noop, GetEssences = noop })
-- NO DATA: 3.3.5a ships no atlases. Hekili's answer the nearest art it has.
local atlases = {
	["auctionhouse-icon-favorite"] = "Interface\\TargetingFrame\\UI-RaidTargetingIcon_1",
	["nameplates-InterruptShield"] = "Interface\\Icons\\Ability_Warrior_ShieldWall",
	["voicechat-icon-speaker-mute"] = "Interface\\Common\\VoiceChat-Muted",
	["communities-icon-redx"] = "Interface\\RaidFrame\\ReadyCheck-NotReady",
	["transmog-icon-revert"] = "Interface\\Buttons\\UI-RotationLeft-Button-Up",
	["poi-door-right"] = "Interface\\Buttons\\UI-SpellbookIcon-NextPage-Up",
	VignetteEventElite = "Interface\\Icons\\INV_Misc_PocketWatch_01",
}
def("C_Texture", { GetAtlasInfo = function(atlas)
	local file = atlases[atlas]
	if not file then return end
	return {
		file = iconID(file), width = 32, height = 32, tilesHorizontally = false, tilesVertically = false,
		leftTexCoord = 0, rightTexCoord = 1, topTexCoord = 0, bottomTexCoord = 1,
	}
end })

-- ── Spell text ──────────────────────────────────────────────────────────────────────────────

local reader
def("GetSpellDescription", function(id)
	if not id or not spellInfo(id) then return end
	if not reader then
		reader = nativeCreateFrame("GameTooltip", "BenillaClassicSpellText", nil, "GameTooltipTemplate")
	end
	reader:SetOwner(UIParent, "ANCHOR_NONE")
	reader:SetHyperlink("spell:" .. nativeID(id))
	local lines = reader:NumLines()
	-- The description is the tooltip's last line; the first is the name.
	local line = lines > 1 and G["BenillaClassicSpellTextTextLeft" .. lines]
	return line and line:GetText() or ""
end)
def("C_Spell", {
	IsSpellDataCached = function(id) return spellInfo(id) ~= nil end,
	DoesSpellExist = function(id) return spellInfo(id) ~= nil end,
	RequestLoadSpellData = function(id)
		schedule(0, function() raise("SPELL_DATA_LOAD_RESULT", id, spellInfo(id) ~= nil) end)
	end,
})

-- ── Nameplates ──────────────────────────────────────────────────────────────────────────────

-- The "nameplateN" tokens and the NAME_PLATE_* events are native (nameplate.rs). 3.4.3 has no
-- count call, and its plate's `UnitFrame` child has no 3.3.5a counterpart.
def("C_NamePlate", {
	GetNamePlates = function() return N.plates() end,
	GetNamePlateForUnit = function(unit) return N.plate(unit) end,
})
-- An aura's caster may be a unit only a nameplate names.
for _, verb in ipairs({ "UnitAura", "UnitBuff", "UnitDebuff" }) do
	local shaped = env[verb]
	def(verb, function(...) return N.classic_call(shaped, ...) end)
end

-- ── The hub ─────────────────────────────────────────────────────────────────────────────────

for _, event in ipairs({
	"SPELLS_CHANGED", "LEARNED_SPELL_IN_TAB", "PLAYER_TALENT_UPDATE", "CHARACTER_POINTS_CHANGED",
	"ACTIVE_TALENT_GROUP_CHANGED", "PLAYER_ENTERING_WORLD",
}) do natives.RegisterEvent(hub, event) end
natives.SetScript(hub, "OnEvent", function(_, event)
	slots, talents = nil, nil
	if event == "PLAYER_ENTERING_WORLD" then entries = entries + 1 end
end)
-- ADDED for a control not held the frame before, UPDATE for any change.
local held, heldSignature = {}, ""
local function watchControl()
	local now, signature, added = {}, "", {}
	for i, l in ipairs(losses("player")) do
		local key = l.spellID .. ":" .. l.lockoutSchool
		now[key] = true
		if not held[key] then added[#added + 1] = i end
		signature = signature .. key .. ":" .. (l.startTime or 0) .. ";"
	end
	local changed = signature ~= heldSignature
	held, heldSignature = now, signature
	for _, i in ipairs(added) do raise("LOSS_OF_CONTROL_ADDED", "player", i) end
	if changed then raise("LOSS_OF_CONTROL_UPDATE", "player") end
end
local moving = false
natives.SetScript(hub, "OnUpdate", function()
	watchControl()
	local now = GetTime()
	runTimers(now)
	if #queue > 0 or next(waiting) then askItems(now) end
	local moves = (GetUnitSpeed("player") or 0) > 0
	if moves ~= moving then
		moving = moves
		raise(moves and "PLAYER_STARTED_MOVING" or "PLAYER_STOPPED_MOVING")
	end
end)
local itemEvents = env.CreateFrame("Frame")
itemEvents:RegisterEvent("GET_ITEM_INFO_RECEIVED")
itemEvents:SetScript("OnEvent", function(_, _, id, success)
	local waiters = loads[id]
	loads[id] = nil
	if success and waiters then for _, func in ipairs(waiters) do run(func) end end
	if not success then asked[id] = nil end
end)

return env
