extends Node


static func signed32(value: int) -> int:
	var result: int = value & 0xffffffff
	if result >= 0x80000000:
		result -= 0x100000000
	return result


static func hash32(x: int, z: int) -> int:
	var h: int = signed32(x * 374761393 + z * 668265263 + 1337)
	h = signed32((h ^ (h >> 13)) * 1274126177)
	return (h ^ (h >> 16)) & 255


@warning_ignore("integer_division")
static func noise(x: int, z: int, scale: int) -> int:
	var gx: int = x / scale
	var gz: int = z / scale
	var tx: int = x % scale
	var tz: int = z % scale
	var a: int = hash32(gx, gz)
	var b: int = hash32(gx + 1, gz)
	var c: int = hash32(gx, gz + 1)
	var d: int = hash32(gx + 1, gz + 1)
	var top: int = a * (scale - tx) + b * tx
	var bottom: int = c * (scale - tx) + d * tx
	return (top * (scale - tz) + bottom * tz) / (scale * scale)


@warning_ignore("integer_division")
static func run_workload() -> String:
	var chunks: Array[PackedByteArray] = []
	chunks.resize(16)
	for cz: int in range(4):
		for cx: int in range(4):
			var chunk: PackedByteArray = PackedByteArray()
			chunk.resize(65536)
			chunks[cz * 4 + cx] = chunk
			var heights: PackedInt32Array = PackedInt32Array()
			heights.resize(256)
			for z: int in range(16):
				for x: int in range(16):
					var world_x: int = cx * 16 + x
					var world_z: int = cz * 16 + z
					heights[z * 16 + x] = 48 + noise(world_x, world_z, 16) / 4 \
						+ noise(world_x, world_z, 8) / 8
			for y: int in range(256):
				for z: int in range(16):
					for x: int in range(16):
						var height: int = heights[z * 16 + x]
						var block: int = 0
						if y == 0:
							block = 4
						elif y < height - 4:
							block = 1
						elif y < height - 1:
							block = 2
						elif y < height:
							block = 3
						elif y < 64:
							block = 5
						chunk[(y * 16 + z) * 16 + x] = block
	var checksum: int = 0
	for c: int in range(16):
		var chunk: PackedByteArray = chunks[c]
		for i: int in range(65536):
			checksum += chunk[i] * (c * 65536 + i + 1)
	return "blocks=1048576\nchecksum=" + str(checksum)


static func read_command() -> String:
	# Pipe reads request one byte so they finish at each command's newline.
	# A large fixed buffer would wait for more input and deadlock the phase protocol.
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
				print("RESULT\n" + run_workload() + "\nEND")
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
