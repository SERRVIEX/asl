use chunks::{serve, Result, Workload};

struct Chunks;

fn hash(x: i32, z: i32) -> i32 {
    // Keep the signed shifts and unchecked 32-bit arithmetic of Chunks.cs.
    let h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(z.wrapping_mul(668_265_263))
        .wrapping_add(1337);
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) & 255
}

fn noise(x: i32, z: i32, scale: i32) -> i32 {
    let gx = x / scale;
    let gz = z / scale;
    let tx = x % scale;
    let tz = z % scale;
    let a = hash(gx, gz);
    let b = hash(gx + 1, gz);
    let c = hash(gx, gz + 1);
    let d = hash(gx + 1, gz + 1);
    let top = a * (scale - tx) + b * tx;
    let bottom = c * (scale - tx) + d * tx;
    (top * (scale - tz) + bottom * tz) / (scale * scale)
}

impl Workload for Chunks {
    fn load() -> Result<Self> {
        Ok(Self)
    }

    fn run(&self) -> Result<String> {
        // Keep all sixteen buffers alive until the final checksum pass.
        let mut chunks = Vec::with_capacity(16);
        for cz in 0..4 {
            for cx in 0..4 {
                chunks.push(vec![0u8; 65_536]);
                let chunk = &mut chunks[cz * 4 + cx];
                let mut heights = vec![0i32; 256];
                for z in 0..16 {
                    for x in 0..16 {
                        let world_x = (cx * 16 + x) as i32;
                        let world_z = (cz * 16 + z) as i32;
                        heights[z * 16 + x] =
                            48 + noise(world_x, world_z, 16) / 4 + noise(world_x, world_z, 8) / 8;
                    }
                }
                for y in 0..256i32 {
                    for z in 0..16 {
                        for x in 0..16 {
                            let height = heights[z * 16 + x];
                            let block = if y == 0 {
                                4
                            } else if y < height - 4 {
                                1
                            } else if y < height - 1 {
                                2
                            } else if y < height {
                                3
                            } else if y < 64 {
                                5
                            } else {
                                0
                            };
                            chunk[(y as usize * 16 + z) * 16 + x] = block;
                        }
                    }
                }
            }
        }

        let mut checksum = 0i64;
        for (c, chunk) in chunks.iter().enumerate() {
            for (i, &block) in chunk.iter().enumerate() {
                checksum += i64::from(block) * (c * 65_536 + i + 1) as i64;
            }
        }
        Ok(format!("blocks=1048576\nchecksum={checksum}"))
    }
}

fn main() -> Result<()> {
    serve::<Chunks>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_shared_golden() {
        assert_eq!(
            Chunks.run().unwrap(),
            include_str!("../golden.txt").trim_end()
        );
    }
}
