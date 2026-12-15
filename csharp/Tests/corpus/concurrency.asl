module Example
{

    // Sixteen by sixteen by sixty-four, which is a chunk anyone would recognise.
    public class Chunk
    {
        public x: int;
        public z: int;
        public blocks: byte[];      // 65536 of them, one byte each - packed, not eight bytes a block
        public solid: int;          // how many are not air, worked out where the chunk was made
    }

    public class Terrain
    {
        public const k_Side: int = 16;
        public const k_Height: int = 256;

        // A height for one column, from its world position. Deterministic and cheap: the point of the
        // example is where the work HAPPENS, not what the work is.
        public static function heightAt(worldX: int, worldZ: int): int
        {
            let h = worldX * 374761393 + worldZ * 668265263;
            h = (h ^ (h >> 13)) * 1274126177;
            h = h ^ (h >> 16);
            if (h < 0) { h = -h; }
            return 40 + h % 24;
        }

        // The whole of one chunk: what each async job below works out.
        public static function build(chunkX: int, chunkZ: int): Chunk
        {
            const chunk = new Chunk();
            chunk.x = chunkX;
            chunk.z = chunkZ;
            chunk.blocks = new byte[Terrain.k_Side * Terrain.k_Side * Terrain.k_Height];

            let solid = 0;
            for (let x = 0; x < Terrain.k_Side; x = x + 1)
            {
                for (let z = 0; z < Terrain.k_Side; z = z + 1)
                {
                    const height = Terrain.heightAt(chunkX * Terrain.k_Side + x,
                                                  chunkZ * Terrain.k_Side + z);
                    const column = (x * Terrain.k_Side + z) * Terrain.k_Height;
                    for (let y = 0; y < height; y = y + 1)
                    {
                        // stone, then dirt, then one of grass on top
                        let block: byte = 1;
                        if (y > height - 4) { block = 3; }
                        if (y == height - 1) { block = 2; }
                        chunk.blocks[column + y] = block;
                        solid = solid + 1;
                    }
                }
            }
            chunk.solid = solid;
            return chunk;
        }

        // A number that depends on every block, so a chunk that came back wrong says so.
        public static function checksum(chunk: Chunk): int
        {
            let sum = 0;
            for (let i = 0; i < chunk.blocks.length; i = i + 1)
                sum = (sum * 31 + chunk.blocks[i]) % 1000003;
            return sum;
        }
    }

    // What the jobs add into. One thread runs everything, so nothing guards it: a job runs from start
    // to its next `await` without anything else running in between.
    public class Tally
    {
        public blocks: int;
    }

    public class Program
    {
        public static function run(): string
        {
            let text = "";

            // ---- four chunks, each its own async job ------------------------------------------------
            //
            // Calling an async function starts it: it runs up to its first await and hands back a
            // promise. Promise.all is the promise of all four.
            const all = Promise.all([Program.chunk(0, 0), Program.chunk(1, 0), Program.chunk(0, 1), Program.chunk(1, 1)]);
            text = text + "pending=" + (all.settled() ? "no" : "yes") + "\n";

            const tally = new Tally();
            const counted = all.then(chunks => {
                foreach (const chunk in chunks) { Program.count(tally, chunk); }
                return chunks;
            });

            // The host drains the loop after every call into a script; a program that wants the answer
            // before it returns runs it itself
            EventLoop.drain();
            const chunks: Chunk[] = counted.outcome();
            const nw = chunks[0];
            const ne = chunks[1];
            const sw = chunks[2];
            const se = chunks[3];

            text = text + "chunks=" + nw.blocks.length + "," + ne.blocks.length + "," +
                   sw.blocks.length + "," + se.blocks.length + "\n";
            text = text + "solid=" + nw.solid + "," + ne.solid + "," + sw.solid + "," + se.solid + "\n";
            text = text + "checksum=" + Terrain.checksum(nw) + "," + Terrain.checksum(ne) + "," +
                   Terrain.checksum(sw) + "," + Terrain.checksum(se) + "\n";

            // The same chunk built here, straight through: async work that does not agree with it is
            // async work that is wrong.
            const checkNw = Terrain.build(0, 0);
            text = text + "agrees=" + (Terrain.checksum(checkNw) == Terrain.checksum(nw) ? "yes" : "no") + "\n";

            const expected = nw.solid + ne.solid + sw.solid + se.solid;
            text = text + "tallied=" + (tally.blocks == expected ? "yes" : "no") + "\n";
            text = text + "blocks=" + tally.blocks + "\n";

            // ---- the order things run in ------------------------------------------------------------
            const order = new Tally();
            let steps = "";
            queueMicrotask(() => { steps = steps + "micro,"; });
            Promise.resolve(1).then(v => { steps = steps + "then,"; return v; });
            Program.ordered(order).then(v => { steps = steps + "async" + v; return v; });
            steps = steps + "sync,";
            EventLoop.drain();
            text = text + "order=" + steps + "\n";

            // ---- a rejection, caught where it is awaited --------------------------------------------
            const caught = Program.guarded();
            EventLoop.drain();
            text = text + "caught=" + caught.outcome();
            return text;
        }

        // One chunk, as an async job: it lets the loop run once before it starts, as a long job would
        // between its pieces.
        private static async function chunk(chunkX: int, chunkZ: int): Promise<Chunk>
        {
            await Promise.resolve(0);
            return Terrain.build(chunkX, chunkZ);
        }

        private static async function ordered(order: Tally): Promise<int>
        {
            await Promise.resolve(0);
            return 1;
        }

        private static async function failing(): Promise<int>
        {
            await Promise.resolve(0);
            throw new InvalidOperationException("no chunk there");
        }

        private static async function guarded(): Promise<string>
        {
            try { await Program.failing(); return "no"; }
            catch (InvalidOperationException e) { return e.message(); }
        }

        private static function count(tally: Tally, chunk: Chunk)
        {
            let solid = 0;
            for (let i = 0; i < chunk.blocks.length; i = i + 1)
            {
                if (chunk.blocks[i] != 0) { solid = solid + 1; }
            }
            tally.blocks = tally.blocks + solid;
        }
    }
}
