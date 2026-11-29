local perk_fns = dofile_once("mods/quant.ew/files/core/perk_fns.lua")
local world_sync = dofile_once("mods/quant.ew/files/system/world_sync/world_sync.lua")

local module = {}

local ptt = 0

local BOSS_FLAGS = {
    { "alchemist", "ew_pf_miniboss_alchemist" },
    { "dragon", "ew_pf_miniboss_dragon" },
    { "pit", "ew_pf_miniboss_pit" },
    { "limbs", "ew_pf_miniboss_limbs" },
    { "wizard", "ew_pf_miniboss_wizard" },
    { "ghost", "ew_pf_miniboss_ghost" },
    { "gate", "ew_pf_miniboss_gate_monsters" },
    { "meat", "ew_pf_miniboss_meat" },
    { "robot", "ew_pf_miniboss_robot" },
    { "fish", "ew_pf_miniboss_fish" },
    { "deer", "ew_pf_miniboss_islandspirit" },
    { "kolmi", "ending_game_completed" },
}

local function send_run_status(mx, my)
    local raw_biome = BiomeMapGetName(mx, my) or ""
    local biome = GameTextGetTranslatedOrNot(raw_biome) or ""
    biome = string.gsub(biome, "%s+", "~")
    if biome == "" then
        biome = "Unknown"
    end
    local orbs = GameGetOrbCountThisRun() or 0
    local bosses = {}
    for i = 1, #BOSS_FLAGS do
        local entry = BOSS_FLAGS[i]
        if GameHasFlagRun(entry[2]) then
            bosses[#bosses + 1] = entry[1]
        end
    end
    local boss_str = #bosses > 0 and table.concat(bosses, ",") or "-"
    local perks = {}
    local my_perks = perk_fns.get_my_perks()
    for perk_id, count in pairs(my_perks) do
        if count > 0 then
            perks[#perks + 1] = perk_id .. ":" .. tostring(count)
        end
    end
    table.sort(perks)
    local perk_str = #perks > 0 and table.concat(perks, ",") or "-"
    net.proxy_send("run_status", biome .. " " .. tostring(orbs) .. " " .. boss_str .. " " .. perk_str)
end

local function send_sync_diag()
    local pending, cps, last_ms, native_ok, budget_ms = world_sync.decode_diagnostics()
    local last_tenths = math.floor(last_ms * 10 + 0.5)
    local budget_tenths = math.floor(budget_ms * 10 + 0.5)
    net.proxy_send(
        "sync_diag",
        tostring(pending)
            .. " "
            .. tostring(cps)
            .. " "
            .. tostring(last_tenths)
            .. " "
            .. (native_ok and "1" or "0")
            .. " "
            .. tostring(budget_tenths)
    )
end

function module.on_world_update()
    local frame = GameGetFrameNum()
    if frame % 60 == 17 then
        send_sync_diag()
    end
    if frame % 120 == 37 then
        local mx, my = EntityGetTransform(ctx.my_player.entity)
        if mx ~= nil then
            send_run_status(mx, my)
        end
    end
    if frame % 4 ~= 2 then
        return
    end
    local rebind = tonumber(ModSettingGet("quant.ew.rebind_ptt") or 42)
    if ModSettingGet("quant.ew.ptt_toggle") then
        if InputIsKeyJustDown(rebind) then
            if ptt == 1 then
                ptt = 0
            else
                ptt = 1
            end
        end
    else
        ptt = 0
        if InputIsKeyDown(rebind) then
            ptt = 1
        end
    end
    local x, y = GameGetCameraPos()
    local mx, my = EntityGetTransform(ctx.my_player.entity)
    if mx == nil then
        return
    end
    local dead = GameHasFlagRun("ew_flag_notplayer_active")
    local polied = EntityHasTag(ctx.my_player.entity, "polymorphed_player")
    local cess = EntityHasTag(ctx.my_player.entity, "polymorphed_cessation")
        and (not ctx.proxy_opt.perma_death or not dead)
    local a = 0
    if dead then
        a = 1
    end
    local b = 0
    if polied then
        b = 1
    end
    local c = 0
    if cess then
        c = 1
    end
    local is_dead = 0
    if GameHasFlagRun("ew_flag_notplayer_active") then
        is_dead = 1
    end
    local d = 0
    if ctx.proxy_opt.no_notplayer or ctx.proxy_opt.perma_death then
        d = 1
    end
    net.proxy_send(
        "cam_pos",
        math.floor(x)
            .. " "
            .. math.floor(y)
            .. " "
            .. math.floor(mx)
            .. " "
            .. math.floor(my)
            .. " "
            .. is_dead
            .. " "
            .. d
            .. " "
            .. ptt
            .. " "
            .. a
            .. " "
            .. b
            .. " "
            .. c
    )
end

return module
