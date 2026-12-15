-- Lua 5.5 has no mutable byte array. Preallocate dense, one-based tables for
-- blocks and heights. Each cell occupies a Lua value slot, even for a byte.

local function int32(value)
    return ((value + 0x80000000) & 0xffffffff) - 0x80000000
end

local function hash(x, z)
    -- Lua's >> zero-fills. Floor division gives the signed shifts used by C#.
    local h = int32(x * 374761393 + z * 668265263 + 1337)
    h = int32((h ~ (h // 8192)) * 1274126177)
    return (h ~ (h // 65536)) & 255
end

local function noise(x, z, scale)
    local gx, gz = x // scale, z // scale
    local tx, tz = x % scale, z % scale
    local top = hash(gx, gz) * (scale - tx) + hash(gx + 1, gz) * tx
    local bottom = hash(gx, gz + 1) * (scale - tx) + hash(gx + 1, gz + 1) * tx
    return (top * (scale - tz) + bottom * tz) // (scale * scale)
end

local function run()
    local chunks = table.create(16)
    for cz = 0, 3 do
        for cx = 0, 3 do
            local chunk = table.create(65536)
            chunks[cz * 4 + cx + 1] = chunk
            local heights = table.create(256)
            for z = 0, 15 do
                for x = 0, 15 do
                    local worldX, worldZ = cx * 16 + x, cz * 16 + z
                    heights[z * 16 + x + 1] = 48 + noise(worldX, worldZ, 16) // 4
                        + noise(worldX, worldZ, 8) // 8
                end
            end

            for y = 0, 255 do
                for z = 0, 15 do
                    local row = z * 16
                    local offset = (y * 16 + z) * 16
                    for x = 1, 16 do
                        local height = heights[row + x]
                        local block = 0
                        if y == 0 then block = 4
                        elseif y < height - 4 then block = 1
                        elseif y < height - 1 then block = 2
                        elseif y < height then block = 3
                        elseif y < 64 then block = 5
                        end
                        chunk[offset + x] = block
                    end
                end
            end
        end
    end

    local checksum = 0
    for c = 1, 16 do
        local chunk = chunks[c]
        local base = (c - 1) * 65536
        for i = 1, 65536 do
            checksum = checksum + chunk[i] * (base + i)
        end
    end
    return "blocks=1048576\nchecksum=" .. checksum
end

-- The parent measures the interval between protocol messages.
local loaded = false
io.stdout:setvbuf("line")
print("READY")
for command in io.lines() do
    if command == "load" then
        assert(not loaded, "already loaded")
        loaded = true
        print("LOADED")
    elseif command == "run" then
        assert(loaded, "not loaded")
        print("RESULT\n" .. run() .. "\nEND")
    elseif command == "dispose" then
        loaded = false
        print("DISPOSED")
    elseif command == "exit" then
        break
    else
        error("unknown command: " .. command)
    end
end
