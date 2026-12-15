local function mandelbrot()
    local size, total = 320, 0
    for py = 0, size - 1 do
        local y0 = py * 2.0 / size - 1.0
        for px = 0, size - 1 do
            local x0 = px * 3.0 / size - 2.0
            local x, y, step = 0.0, 0.0, 0
            while step < 50 do
                local xx, yy = x * x, y * y
                if xx + yy > 4.0 then break end
                y = 2.0 * x * y + y0
                x = xx - yy + x0
                step = step + 1
            end
            total = total + step
        end
    end
    return total
end

local function loop(iterations, multiplier, increment)
    local a, f = 1, 0.0
    for _ = 1, iterations do
        a = (a * multiplier + increment) & 0x7fffffff
        f = f + (a & 1023) * 0.5 - f * 0.001
    end
    return a + math.floor(f * 1000.0 + 0.5)
end

local function fibonacci(n)
    if n <= 1 then return n end
    return fibonacci(n - 1) + fibonacci(n - 2)
end

local function sieve()
    local limit, composite = 200000, {}
    for i = 0, limit do composite[i] = false end
    local i = 2
    while i * i <= limit do
        if not composite[i] then
            for j = i * i, limit, i do composite[j] = true end
        end
        i = i + 1
    end
    local count = 0
    for j = 2, limit do
        if not composite[j] then count = count + 1 end
    end
    return count
end

local json = arg[1] == "json" and dofile(assert(arg[2], "missing json.lua path"))

local function jsonRoundTrip()
    local mob = {
        name = "zombie", hp = 100, speed = 3.5, damage = 7.5, hostile = true,
        drops = { "bone", "flesh", "coin" }, spawn = { minY = 0, maxY = 64, light = 7 }
    }
    local total = 0
    for _ = 1, 100000 do
        local text = json.encode(mob)
        local back = json.decode(text)
        total = total + #text + back.hp + back.spawn.maxY
    end
    return total
end

local function strings()
    local total = 0
    for i = 0, 99999 do
        local a = "mob" .. i .. ":" .. (i * 3) .. "/" .. "hp"
        local b = string.format("mob %d hp %d at %d,%d", i, i % 100, i * 2, i * 7)
        total = total + #a + #b
    end
    return total
end

local function list()
    local values, state = {}, 12345
    for i = 1, 1000000 do
        state = (state * 1103515245 + 12345) & 0x7fffffff
        values[i] = state % 1000000
    end
    table.sort(values)
    local total, previous = 0, -1
    for i = 1, #values do
        local value = values[i]
        if value < previous then error("list out of order") end
        total = total + value
        previous = value
    end
    return total
end

local workloads = {
    mandelbrot = mandelbrot, fib = function() return fibonacci(27) end, sieve = sieve,
    loop = function() return loop(1000000, 1664525, 1013904223) end,
    loop50m = function() return loop(50000000, 1103515245, 12345) end,
    json = jsonRoundTrip, strings = strings, list = list
}
local run = workloads[arg[1]]
assert(#arg == (json and 2 or 1) and run, "expected a workload name and, for JSON, a module path")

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
