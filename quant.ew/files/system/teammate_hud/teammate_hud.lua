local player_backup = dofile_once("mods/quant.ew/files/system/player_backup/player_backup.lua")

local module = {}

local gui = nil
local enabled = true
local hud_corner = "br"
local hud_compact = false
local hud_show_biome = true
local last_setting_check = -60
local last_biome_check = -30
local biome_cache = {}

local function short_biome_label(tx, ty)
    local raw = BiomeMapGetName(tx, ty) or ""
    if raw == "" or raw == "_EMPTY_" then
        return ""
    end
    if string.find(raw, "holymountain", 1, true) ~= nil then
        return "[HM]"
    end
    local name = GameTextGetTranslatedOrNot(raw)
    if name == nil or name == "" or name == raw then
        name = string.gsub(raw, "^%$biome_", "")
        name = string.gsub(name, "_", " ")
    end
    if #name > 14 then
        name = string.sub(name, 1, 13) .. "~"
    end
    return "(" .. name .. ")"
end

local function refresh_biome_cache(peers)
    local next_cache = {}
    for _, peer_id in ipairs(peers) do
        local data = ctx.players[peer_id]
        local ent = data and data.entity
        if ent ~= nil and EntityGetIsAlive(ent) and not data.dc then
            local tx, ty = EntityGetTransform(ent)
            if tx ~= nil and ty ~= nil then
                next_cache[peer_id] = short_biome_label(tx, ty)
            end
        end
    end
    biome_cache = next_cache
end

local function render_hud(frame)
    local my_ent = ctx.my_player and ctx.my_player.entity
    local mx, my
    if my_ent ~= nil and EntityGetIsAlive(my_ent) then
        mx, my = EntityGetTransform(my_ent)
    end

    local peers = {}
    if enabled then
        for peer_id, data in pairs(ctx.players) do
            if peer_id ~= ctx.my_id and data ~= nil then
                peers[#peers + 1] = peer_id
            end
        end
    end
    local show_hm_warp = player_backup.can_warp_to_hm()
    if #peers == 0 and not show_hm_warp then
        if gui ~= nil then
            GuiStartFrame(gui)
        end
        return
    end
    table.sort(peers)

    if hud_show_biome and not hud_compact and (frame - last_biome_check >= 30) then
        last_biome_check = frame
        refresh_biome_cache(peers)
    end

    if gui == nil then
        gui = GuiCreate()
    end
    GuiStartFrame(gui)
    GuiZSet(gui, 12)

    local screen_w, screen_h = GuiGetScreenDimensions(gui)
    local row_h = hud_compact and 9 or 11
    local margin_x = 8
    local is_right = (hud_corner == "br" or hud_corner == "tr")
    local is_top = (hud_corner == "tr" or hud_corner == "tl")

    local start_y
    if is_top then
        start_y = is_right and 76 or 52
    else
        start_y = screen_h - 26 - (#peers * row_h)
    end

    if show_hm_warp then
        local btn_text = "[Warp to HM]"
        local bw = GuiGetTextDimensions(gui, btn_text)
        local bx = is_right and (screen_w - margin_x - bw) or margin_x
        local by = is_top and (start_y + (#peers * row_h) + 2) or (start_y - 13)
        GuiColorSetForNextWidget(gui, 0.55, 0.9, 1.0, 0.95)
        if GuiButton(gui, 74201, bx, by, btn_text) then
            player_backup.warp_to_recent_hm("Warped to ")
        end
    end

    for idx = 1, #peers do
        local peer_id = peers[idx]
        local data = ctx.players[peer_id]
        local ent = data.entity
        local name = data.name or "?"
        local max_name = hud_compact and 10 or 14
        if #name > max_name then
            name = string.sub(name, 1, max_name - 1) .. "~"
        end

        local dist_str = ""
        if mx ~= nil and ent ~= nil and EntityGetIsAlive(ent) then
            local tx, ty = EntityGetTransform(ent)
            if tx ~= nil then
                local dx, dy = tx - mx, ty - my
                dist_str = " " .. tostring(math.floor(math.sqrt(dx * dx + dy * dy) / 10 + 0.5)) .. "m"
            end
        end

        local biome_str = ""
        if hud_show_biome and not hud_compact and not data.dc then
            local label = biome_cache[peer_id]
            if label ~= nil and label ~= "" then
                biome_str = " " .. label
            end
        end

        local status_text
        local r, g, b = 0.85, 0.95, 0.85
        if data.dc then
            status_text = "[DC]"
            r, g, b = 0.6, 0.6, 0.6
        elseif ent ~= nil and EntityGetIsAlive(ent) and EntityHasTag(ent, "heart_statue") then
            status_text = "[STATUE]"
            r, g, b = 1.0, 0.82, 0.3
        elseif
            (data.status ~= nil and data.status.is_alive == false)
            or (ent ~= nil and EntityGetIsAlive(ent) and EntityHasTag(ent, "ew_notplayer"))
        then
            status_text = "[DEAD]"
            r, g, b = 1.0, 0.35, 0.35
        elseif data.status ~= nil and data.status.max_hp ~= nil and data.status.max_hp > 0 then
            local hp = math.max(0, math.floor((data.status.hp or 0) * 25 + 0.5))
            local max_hp = math.max(1, math.floor(data.status.max_hp * 25 + 0.5))
            local frac = hp / max_hp
            if frac < 0.25 then
                r, g, b = 1.0, 0.35, 0.35
            elseif frac < 0.55 then
                r, g, b = 1.0, 0.82, 0.35
            elseif biome_cache[peer_id] == "[HM]" then
                r, g, b = 0.55, 0.92, 1.0
            else
                r, g, b = 0.45, 0.95, 0.45
            end
            status_text = tostring(hp) .. "/" .. tostring(max_hp)
        else
            status_text = "OK"
            r, g, b = 0.8, 0.85, 0.9
        end

        local y = start_y + (idx - 1) * row_h
        local sep = hud_compact and " " or ": "
        local line = name .. sep .. status_text .. dist_str .. biome_str
        local tw = GuiGetTextDimensions(gui, line)
        local x = is_right and (screen_w - margin_x - tw) or margin_x
        GuiColorSetForNextWidget(gui, r, g, b, 0.92)
        GuiText(gui, x, y, line)
    end
end

function module.on_world_update()
    local frame = GameGetFrameNum()
    if frame - last_setting_check >= 60 then
        last_setting_check = frame
        local v = ModSettingGet("quant.ew.teammate_hud")
        enabled = (v == nil) or (v == true)
        local c = ModSettingGet("quant.ew.teammate_hud_corner")
        if c == "br" or c == "tr" or c == "bl" or c == "tl" then
            hud_corner = c
        else
            hud_corner = "br"
        end
        hud_compact = ModSettingGet("quant.ew.teammate_hud_compact") == true
        local sb = ModSettingGet("quant.ew.teammate_hud_show_biome")
        hud_show_biome = (sb == nil) or (sb == true)
    end
    if ctx.run_ended or (not enabled and not ctx.proxy_opt.allow_hm_warp) then
        if gui ~= nil then
            GuiStartFrame(gui)
        end
        return
    end
    render_hud(frame)
end

return module
