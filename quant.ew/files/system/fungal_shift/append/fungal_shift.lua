local old_fungal_shift = fungal_shift

function fungal_shift(entity, x, y, debug_no_limits)
    local old_convert_mat = ConvertMaterialEverywhere
    local old_get_text = GameTextGet
    local old_print_important = GamePrintImportant
    local from_material_name = ""
    local changed_anything = false
    local deferred_banner = nil
    function ConvertMaterialEverywhere(mat_from, mat_to)
        CrossCall("ew_fungal_shift_conversion", mat_from, mat_to)
        old_convert_mat(mat_from, mat_to)
        changed_anything = true
    end
    function GameTextGet(arg1, arg2, arg3, arg4)
        if arg1 == "$logdesc_reality_mutation" then
            from_material_name = arg2
        end
        if arg3 == nil then
            return old_get_text(arg1, arg2)
        elseif arg4 == nil then
            return old_get_text(arg1, arg2, arg3)
        else
            return old_get_text(arg1, arg2, arg3, arg4)
        end
    end
    function GamePrintImportant(title, desc, deco)
        deferred_banner = { title, desc, deco }
    end
    old_fungal_shift(entity, x, y, debug_no_limits)
    ConvertMaterialEverywhere = old_convert_mat
    GameTextGet = old_get_text
    GamePrintImportant = old_print_important
    local iter = tonumber(GlobalsGetValue("fungal_shift_iteration", "0"))
    if changed_anything then
        CrossCall("ew_fungal_shift", iter, from_material_name)
    elseif deferred_banner ~= nil then
        if deferred_banner[3] ~= nil then
            old_print_important(deferred_banner[1], deferred_banner[2], deferred_banner[3])
        elseif deferred_banner[2] ~= nil then
            old_print_important(deferred_banner[1], deferred_banner[2])
        else
            old_print_important(deferred_banner[1])
        end
    end
end
