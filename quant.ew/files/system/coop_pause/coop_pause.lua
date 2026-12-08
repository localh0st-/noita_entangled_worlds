local module = {}

local COOP_PAUSE_BIT = 32
local ESC_PAUSE_BIT = 4
local DEFAULT_PAUSE_KEY = 72 -- Key_PAUSE (Pause/Break)

local coop_paused = false
local paused_by = ""
local last_toggle_time = -10
local gui = GuiCreate()

local function has_bit(val, bit_val)
    if val == nil then
        return false
    end
    return math.floor(val / bit_val) % 2 == 1
end

local function get_pause_key()
    local raw = ModSettingGet("quant.ew.rebind_pause")
    local num = tonumber(raw)
    if num == nil then
        return DEFAULT_PAUSE_KEY
    end
    return num
end

local function apply_engine_pause(paused)
    if np.GetPauseState == nil or np.SetPauseState == nil then
        return
    end
    if paused then
        np.EnableGameSimulatePausing(true)
        local cur = np.GetPauseState()
        if not has_bit(cur, COOP_PAUSE_BIT) then
            np.SetPauseState(cur + COOP_PAUSE_BIT)
        end
    else
        local cur = np.GetPauseState()
        if has_bit(cur, COOP_PAUSE_BIT) then
            np.SetPauseState(cur - COOP_PAUSE_BIT)
        end
        np.EnableGameSimulatePausing(false)
    end
end

local function request_toggle(target_paused)
    local now = GameGetRealWorldTimeSinceStarted()
    if now - last_toggle_time < 0.25 then
        return
    end
    last_toggle_time = now
    net.proxy_send("coop_pause", target_paused and "1" or "0")
    net.proxy_send("flush", "")
    pcall(ewext.netmanager_flush)
end

local function set_from_proxy(paused, by)
    local changed = (coop_paused ~= paused)
    coop_paused = paused
    paused_by = by or ""
    ctx.coop_paused = paused
    apply_engine_pause(paused)
    if changed then
        local who = paused_by ~= "" and paused_by or "a teammate"
        if paused then
            GamePrint("Game paused by " .. who)
        else
            GamePrint("Game resumed by " .. who)
        end
    end
end

local function draw_pause_overlay()
    if np.GetPauseState ~= nil and has_bit(np.GetPauseState(), ESC_PAUSE_BIT) then
        return
    end
    GuiStartFrame(gui)
    local w, h = GuiGetScreenDimensions(gui)
    local title = "GAME PAUSED"
    local sub = paused_by ~= "" and ("Paused by " .. paused_by) or "Paused"
    local hint = "Press Pause key or click below to resume"
    local btn_label = "[ Resume ]"

    local tw = GuiGetTextDimensions(gui, title)
    local sw = GuiGetTextDimensions(gui, sub)
    local hw = GuiGetTextDimensions(gui, hint)
    local bw = GuiGetTextDimensions(gui, btn_label)

    local box_w = math.max(tw, sw, hw, bw) + 28
    local box_h = 62
    local bx = math.floor((w - box_w) / 2)
    local by = math.floor(h * 0.22)

    GuiZSetForNextWidget(gui, 5)
    GuiImageNinePiece(gui, 2001, bx, by, box_w, box_h, 0.85, "data/ui_gfx/decorations/9piece0_gray.png")

    GuiColorSetForNextWidget(gui, 1.0, 0.85, 0.35, 1.0)
    GuiText(gui, math.floor((w - tw) / 2), by + 6, title)

    GuiColorSetForNextWidget(gui, 0.95, 0.95, 0.95, 1.0)
    GuiText(gui, math.floor((w - sw) / 2), by + 20, sub)

    GuiColorSetForNextWidget(gui, 0.75, 0.75, 0.75, 1.0)
    GuiText(gui, math.floor((w - hw) / 2), by + 32, hint)

    GuiColorSetForNextWidget(gui, 0.55, 0.95, 0.55, 1.0)
    if GuiButton(gui, 2002, math.floor((w - bw) / 2), by + 46, btn_label) then
        request_toggle(false)
    end
end

local function on_pause_pre_update()
    if not coop_paused then
        return
    end
    if ctx.run_ended then
        set_from_proxy(false, "")
        return
    end
    apply_engine_pause(true)
    if not ctx.is_texting then
        local pause_key = get_pause_key()
        if pause_key ~= 0 and InputIsKeyJustDown(pause_key) then
            request_toggle(false)
            return
        end
    end
    draw_pause_overlay()
end

ctx.cap.coop_pause = {
    set_from_proxy = set_from_proxy,
    is_paused = function()
        return coop_paused
    end,
    on_pause_pre_update = on_pause_pre_update,
}

function module.on_local_player_spawn()
    if ctx.pending_coop_pause ~= nil then
        local pending = ctx.pending_coop_pause
        ctx.pending_coop_pause = nil
        set_from_proxy(pending.paused, pending.by)
    end
end

function module.on_world_update()
    if ctx.run_ended then
        if coop_paused then
            set_from_proxy(false, "")
        end
        return
    end
    if coop_paused then
        apply_engine_pause(true)
        return
    end
    if not ctx.is_texting and not ctx.is_paused then
        local pause_key = get_pause_key()
        if pause_key ~= 0 and InputIsKeyJustDown(pause_key) then
            request_toggle(true)
        end
    end
end

return module
