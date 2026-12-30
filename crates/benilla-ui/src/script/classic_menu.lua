-- The Classic layer's dropdown and property widgets: the mixins behind classic_menu.xml's
-- templates, `UIDropDownMenu_AddSeparator`, and `info.customFrame` on the stock menus. Runs once,
-- after classic_api.lua, in the environment it returned.

local env = ...
local G = getmetatable(env).__index
local function def(name, value) rawset(env, name, value) end

-- ── Properties ──────────────────────────────────────────────────────────────────────────────

local Binding = {}
def("PropertyBindingMixin", Binding)

function Binding:RegisterStateUpdateEvent(event, callback)
	self.stateUpdateEvents = self.stateUpdateEvents or {}
	self.stateUpdateEvents[event] = callback or self.UpdateVisibleState
	self:RegisterEvent(event)
end
function Binding:UnregisterStateUpdateEvent(event)
	if self.stateUpdateEvents then
		self.stateUpdateEvents[event] = nil
		self:UnregisterEvent(event)
	end
end
function Binding:RegisterPropertyChangeHandler(event, callback)
	self.propertyChangeEvents = self.propertyChangeEvents or {}
	self.propertyChangeEvents[event] = callback or self.UpdateVisibleState
end
function Binding:UnregisterPropertyChangeHandler(event)
	if self.propertyChangeEvents then self.propertyChangeEvents[event] = nil end
end
function Binding:OnEvent(event, ...)
	local call = self.stateUpdateEvents and self.stateUpdateEvents[event]
	if call then call(self, ...) end
end
function Binding:OnPropertyChanged(event, ...)
	local call = self.propertyChangeEvents and self.propertyChangeEvents[event]
	if call then call(self, ...) end
end

function Binding:SetAccessorFunction(accessor) self.accessor, self.shouldPassSelfToAccessor = accessor, false end
function Binding:SetAccessorFunctionThroughSelf(accessor) self.accessor, self.shouldPassSelfToAccessor = accessor, true end
function Binding:SetMutatorFunction(mutator) self.mutator, self.shouldPassSelfToMutator = mutator, false end
function Binding:SetMutatorFunctionThroughSelf(mutator) self.mutator, self.shouldPassSelfToMutator = mutator, true end
function Binding:CallAccessor(...)
	if self.shouldPassSelfToAccessor then return self:accessor(...) end
	return self.accessor(...)
end
function Binding:CallMutator(...)
	if self.shouldPassSelfToMutator then return self:mutator(...) end
	return self.mutator(...)
end

function Binding:SetVisibilityQueryFunction(isVisible)
	assert(type(isVisible) == "function")
	self.isVisible = isVisible
end
function Binding:CallVisibilityQuery()
	if self.isVisible then return self:isVisible() end
	return true
end
function Binding:UpdateVisibleState()
	local show = self:CallVisibilityQuery()
	if show then self:Show() else self:Hide() end
	return show
end

function Binding:AddStateTooltipString(state, text)
	self.tooltipStrings = self.tooltipStrings or {}
	self.tooltipStrings[state] = text
end
function Binding:GetStateTooltipString(state) return self.tooltipStrings and self.tooltipStrings[state] or "" end
function Binding:SetTooltipFunction(func) self.tooltipFunction = func end
function Binding:GetTooltipFunction() return self.tooltipFunction end
function Binding:SetTooltip(state)
	local tooltip, func = self.tooltipFrame, self.tooltipFunction
	tooltip:ClearLines()
	tooltip:SetOwner(self, self.tooltipPoint or "ANCHOR_RIGHT")
	tooltip:SetText(func and func(state) or self:GetStateTooltipString(state))
	tooltip:Show()
end
function Binding:UpdateTooltipForState(state)
	if self.tooltipFrame and self.tooltipFrame:IsOwned(self) then self:SetTooltip(state) end
end
function Binding:OnEnter()
	if self.tooltipFrame then self:SetTooltip(self:CallAccessor()) end
end
function Binding:OnLeave()
	if self.tooltipFrame then self.tooltipFrame:Hide() end
end

local Slider = {}
def("PropertySliderMixin", Slider)

-- 3.4.x tells `OnValueChanged` whether the user moved the thumb; 3.3.5a does not say. A change
-- made by one of these calls is Lua's, any other is the user's.
local methods = getmetatable(CreateFrame("Slider")).__index
for _, name in ipairs({ "SetValue", "SetMinMaxValues", "SetValueStep" }) do
	local native = methods[name]
	Slider[name] = function(self, ...)
		local outer = self.settingValue
		self.settingValue = true
		local ok, err = pcall(native, self, ...)
		self.settingValue = outer
		if not ok then error(err, 2) end
	end
end
function Slider:OnValueChanged(value)
	local isMouse = not self.settingValue
	if isMouse and self.mutator then self:CallMutator(value) end
	self:OnPropertyChanged("OnValueChanged", value, isMouse)
end
function Slider:UpdateVisibleState()
	if Binding.UpdateVisibleState(self) then
		local value = self:CallAccessor()
		self:SetEnabled(value ~= nil)
		if value ~= nil then self:SetValue(value) end
	end
end

local UnitPopupSlider = {}
def("UnitPopupSliderMixin", UnitPopupSlider)
local function parentScript(self, script)
	local parent = self:GetParent()
	local handler = parent and parent:GetScript(script)
	if handler then handler(parent) end
end
function UnitPopupSlider:OnEnter()
	parentScript(self, "OnEnter")
	Binding.OnEnter(self)
end
function UnitPopupSlider:OnLeave()
	parentScript(self, "OnLeave")
	Binding.OnLeave(self)
end

local FontString = {}
def("PropertyFontStringMixin", FontString)
local function readOnly() error("PropertyFontStringMixin cannot change a property, only read it.") end
FontString.SetMutator, FontString.SetMutatorFunctionThroughSelf = readOnly, readOnly
function FontString:SetText(...) self.Text:SetText(...) end

-- ── Dropdown menus ──────────────────────────────────────────────────────────────────────────

local Entry = {}
def("UIDropDownCustomMenuEntryMixin", Entry)
function Entry:GetPreferredEntryWidth() return self:GetWidth() end
function Entry:GetPreferredEntryHeight() return self:GetHeight() end
function Entry:OnSetOwningButton() end
-- The list, not the button, is the parent: the stock handlers read the level off it.
function Entry:SetOwningButton(button)
	self:SetParent(button:GetParent())
	self.owningButton = button
	self:OnSetOwningButton()
end
function Entry:GetOwningDropdown() return self.owningButton and self.owningButton:GetParent() end
function Entry:SetContextData(data) self.contextData = data end
function Entry:GetContextData() return self.contextData end
function Entry:OnEnter()
	local list = self:GetOwningDropdown()
	if list then UIDropDownMenu_StopCounting(list) end
end
function Entry:OnLeave()
	local list = self:GetOwningDropdown()
	if list then UIDropDownMenu_StartCounting(list) end
end

-- A 3.4.3 list button's hover, which 3.3.5a writes inline in the button's template: a custom
-- entry's XML names these.
def("UIDropDownMenuButton_OnEnter", function(self)
	local list = self:GetParent()
	CloseDropDownMenus(list:GetID() + 1)
	if self.Highlight then self.Highlight:Show() end
	UIDropDownMenu_StopCounting(list)
end)
def("UIDropDownMenuButton_OnLeave", function(self)
	if self.Highlight then self.Highlight:Hide() end
	UIDropDownMenu_StartCounting(self:GetParent())
	GameTooltip:Hide()
end)

local attached = {} -- list button → the custom frame standing in its place
local hooked = {}
local function detach(button)
	local frame = attached[button]
	if not frame then return end
	attached[button] = nil
	frame:Hide()
	frame:ClearAllPoints()
	frame:SetParent(UIParent)
end

local function attach(list, button, frame)
	for other, held in pairs(attached) do
		if held == frame then detach(other) end
	end
	if not hooked[list] then
		hooked[list] = true
		list:HookScript("OnHide", function(self)
			for held in pairs(attached) do
				if held:GetParent() == self then detach(held) end
			end
		end)
	end
	attached[button] = frame
	if frame.SetOwningButton then
		frame:SetOwningButton(button)
	else
		frame:SetParent(list)
		frame.owningButton = button
	end
	frame:ClearAllPoints()
	frame:SetAllPoints(button)
	button:Hide()
	frame:Show()
	local width = frame.GetPreferredEntryWidth and frame:GetPreferredEntryWidth() or 0
	if width > (list.maxWidth or 0) then list.maxWidth = width end
end

def("UIDropDownMenu_AddButton", function(info, level)
	G.UIDropDownMenu_AddButton(info, level)
	local list = G["DropDownList" .. (level or 1)]
	local button = G[list:GetName() .. "Button" .. list.numButtons]
	detach(button)
	if info.customFrame then attach(list, button, info.customFrame) end
end)

-- 3.3.5a ships no divider art: a blank line that takes no clicks.
def("UIDropDownMenu_AddSeparator", function(level)
	env.UIDropDownMenu_AddButton({ text = "", isTitle = true, notCheckable = true }, level)
end)
