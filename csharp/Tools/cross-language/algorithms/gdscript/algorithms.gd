extends Node


static func mandelbrot() -> int:
	const SIZE: int = 320
	var total: int = 0
	for py: int in range(SIZE):
		var y0: float = py * 2.0 / SIZE - 1.0
		for px: int in range(SIZE):
			var x0: float = px * 3.0 / SIZE - 2.0
			var x: float = 0.0
			var y: float = 0.0
			var step: int = 0
			while step < 50:
				var xx: float = x * x
				var yy: float = y * y
				if xx + yy > 4.0:
					break
				y = 2.0 * x * y + y0
				x = xx - yy + x0
				step += 1
			total += step
	return total


static func arithmetic_loop() -> int:
	var a: int = 1
	var f: float = 0.0
	for i: int in range(1000000):
		a = (a * 1664525 + 1013904223) & 0x7fffffff
		f = f + (a & 1023) * 0.5 - f * 0.001
	return a + floori(f * 1000.0 + 0.5)


static func loop50m() -> int:
	var a: int = 1
	var f: float = 0.0
	for i: int in range(50000000):
		a = (a * 1103515245 + 12345) & 0x7fffffff
		f = f + (a & 1023) * 0.5 - f * 0.001
	return a + floori(f * 1000.0 + 0.5)


static func fibonacci(n: int) -> int:
	if n <= 1:
		return n
	return fibonacci(n - 1) + fibonacci(n - 2)


static func sieve() -> int:
	const LIMIT: int = 200000
	var composite: PackedByteArray = PackedByteArray()
	composite.resize(LIMIT + 1)
	composite.fill(0)
	var i: int = 2
	while i * i <= LIMIT:
		if composite[i] == 0:
			for j: int in range(i * i, LIMIT + 1, i):
				composite[j] = 1
		i += 1
	var count: int = 0
	for j: int in range(2, LIMIT + 1):
		if composite[j] == 0:
			count += 1
	return count


static func json_roundtrip() -> int:
	var mob: Dictionary = {
		"name": "zombie", "hp": 100, "speed": 3.5, "damage": 7.5, "hostile": true,
		"drops": ["bone", "flesh", "coin"], "spawn": {"minY": 0, "maxY": 64, "light": 7},
	}
	var total: int = 0
	for i: int in range(100000):
		var text: String = JSON.stringify(mob, "", false)
		var back: Dictionary = JSON.parse_string(text)
		total += text.length() + int(back.hp) + int(back.spawn.maxY)
	return total


static func strings() -> int:
	var total: int = 0
	for i: int in range(100000):
		var a: String = "mob" + str(i) + ":" + str(i * 3) + "/" + "hp"
		var b: String = "mob %d hp %d at %d,%d" % [i, i % 100, i * 2, i * 7]
		total += a.length() + b.length()
	return total


static func sort_list() -> int:
	var values: Array[int] = []
	var s: int = 12345
	for i: int in range(1000000):
		s = (s * 1103515245 + 12345) & 0x7fffffff
		values.append(s % 1000000)
	values.sort()
	var total: int = 0
	var previous: int = -1
	for value: int in values:
		if value < previous:
			push_error("list out of order")
			return -1
		total += value
		previous = value
	return total


static func run_workload(workload: String) -> int:
	match workload:
		"mandelbrot":
			return mandelbrot()
		"loop":
			return arithmetic_loop()
		"loop50m":
			return loop50m()
		"fib":
			return fibonacci(27)
		"sieve":
			return sieve()
		"json":
			return json_roundtrip()
		"strings":
			return strings()
		"list":
			return sort_list()
	return -1


static func read_command() -> String:
	# A larger blocking read can wait past the newline while the parent waits for our reply.
	var command: String = ""
	while true:
		var value: PackedByteArray = OS.read_buffer_from_stdin(1)
		if value.is_empty():
			return "exit"
		if value[0] == 10:
			return command
		if value[0] != 13:
			command += char(value[0])
	return "exit"


func _ready() -> void:
	var args: PackedStringArray = OS.get_cmdline_user_args()
	const WORKLOADS := ["mandelbrot", "loop", "loop50m", "fib", "sieve", "json", "strings", "list"]
	if args.size() != 1 or args[0] not in WORKLOADS:
		push_error("expected workload: " + ", ".join(WORKLOADS))
		get_tree().quit(1)
		return
	var loaded: bool = false
	printerr("GDSCRIPT_BUILD debug=%s editor=%s version=%s" % [
		OS.is_debug_build(), Engine.is_editor_hint(), Engine.get_version_info().string])
	print("READY")
	while true:
		match read_command():
			"load":
				if loaded:
					push_error("already loaded")
					get_tree().quit(1)
					return
				loaded = true
				print("LOADED")
			"run":
				if not loaded:
					push_error("not loaded")
					get_tree().quit(1)
					return
				var result: int = run_workload(args[0])
				if result < 0:
					get_tree().quit(1)
					return
				print("RESULT\n" + str(result) + "\nEND")
			"dispose":
				loaded = false
				print("DISPOSED")
			"exit":
				get_tree().quit()
				return
			_:
				push_error("unknown command")
				get_tree().quit(1)
				return
