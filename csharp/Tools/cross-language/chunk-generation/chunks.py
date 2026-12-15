"""Generate bytearray chunks with a list of Python integer heights per chunk."""

import sys


def int32(value):
    """Wrap Python integers to signed 32 bits before each arithmetic shift."""
    return ((value + 0x80000000) & 0xFFFFFFFF) - 0x80000000


def hash_grid(x, z):
    h = int32(x * 374761393 + z * 668265263 + 1337)
    h = int32((h ^ (h >> 13)) * 1274126177)
    return (h ^ (h >> 16)) & 255


def noise(x, z, scale):
    gx, gz = x // scale, z // scale
    tx, tz = x % scale, z % scale
    top = hash_grid(gx, gz) * (scale - tx) + hash_grid(gx + 1, gz) * tx
    bottom = hash_grid(gx, gz + 1) * (scale - tx) + hash_grid(gx + 1, gz + 1) * tx
    return (top * (scale - tz) + bottom * tz) // (scale * scale)


def run():
    chunks = []
    for cz in range(4):
        for cx in range(4):
            chunk = bytearray(65536)
            chunks.append(chunk)
            heights = [0] * 256
            for z in range(16):
                for x in range(16):
                    world_x, world_z = cx * 16 + x, cz * 16 + z
                    heights[z * 16 + x] = (
                        48 + noise(world_x, world_z, 16) // 4
                        + noise(world_x, world_z, 8) // 8
                    )

            for y in range(256):
                for z in range(16):
                    row = z * 16
                    offset = (y * 16 + z) * 16
                    for x in range(16):
                        height = heights[row + x]
                        block = 0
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
                        chunk[offset + x] = block

    checksum = 0
    for c, chunk in enumerate(chunks):
        for weight, block in enumerate(chunk, start=c * 65536 + 1):
            checksum += block * weight
    return f"blocks=1048576\nchecksum={checksum}"


def main():
    # Flush each response so the parent can time the phases over pipes.
    loaded = False
    print("READY", flush=True)
    for line in sys.stdin:
        command = line.rstrip("\r\n")
        if command == "load":
            if loaded:
                raise RuntimeError("already loaded")
            loaded = True
            print("LOADED", flush=True)
        elif command == "run":
            if not loaded:
                raise RuntimeError("not loaded")
            print(f"RESULT\n{run()}\nEND", flush=True)
        elif command == "dispose":
            loaded = False
            print("DISPOSED", flush=True)
        elif command == "exit":
            break
        else:
            raise ValueError(f"unknown command: {command}")


if __name__ == "__main__":
    main()
