function hash(x: int, z: int): int
{
    let h = x * 374761393 + z * 668265263 + 1337;
    h = (h ^ (h >> 13)) * 1274126177;
    return (h ^ (h >> 16)) & 255;
}

function noise(x: int, z: int, scale: int): int
{
    const gx = x / scale;
    const gz = z / scale;
    const tx = x % scale;
    const tz = z % scale;
    const a = hash(gx, gz);
    const b = hash(gx + 1, gz);
    const c = hash(gx, gz + 1);
    const d = hash(gx + 1, gz + 1);
    const top = a * (scale - tx) + b * tx;
    const bottom = c * (scale - tx) + d * tx;
    return (top * (scale - tz) + bottom * tz) / (scale * scale);
}

const chunks = new byte[16][];
for (let cz = 0; cz < 4; cz++)
{
    for (let cx = 0; cx < 4; cx++)
    {
        const chunkIndex = cz * 4 + cx;
        const chunk = new byte[65536];
        chunks[chunkIndex] = chunk;
        const heights = new int[256];
        for (let z = 0; z < 16; z++)
        {
            for (let x = 0; x < 16; x++)
            {
                const worldX = cx * 16 + x;
                const worldZ = cz * 16 + z;
                heights[z * 16 + x] = 48 + noise(worldX, worldZ, 16) / 4 + noise(worldX, worldZ, 8) / 8;
            }
        }
        for (let y = 0; y < 256; y++)
        {
            for (let z = 0; z < 16; z++)
            {
                for (let x = 0; x < 16; x++)
                {
                    const height = heights[z * 16 + x];
                    let block = (byte)0;
                    if (y == 0) block = 4;
                    else if (y < height - 4) block = 1;
                    else if (y < height - 1) block = 2;
                    else if (y < height) block = 3;
                    else if (y < 64) block = 5;
                    chunk[(y * 16 + z) * 16 + x] = block;
                }
            }
        }
    }
}

let checksum = 0L;
for (let chunkIndex = 0; chunkIndex < 16; chunkIndex++)
{
    const chunk = chunks[chunkIndex];
    for (let i = 0; i < 65536; i++)
        checksum += chunk[i] * (long)(chunkIndex * 65536 + i + 1);
}
return $"blocks=1048576\nchecksum={checksum}";
