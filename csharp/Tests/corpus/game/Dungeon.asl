module Game
{
    import { List } from System.Collections;
    import { Random } from System;

    // What a tile is. An enum, so a wall cannot be confused with a floor by arithmetic.
    public enum Tile { Wall, Floor, Door, Chest }

    // A room. A struct, because a room IS its four numbers - copying one copies the room.
    public struct Room
    {
        public x: int;
        public y: int;
        public width: int;
        public height: int;

        public function centreX(): int { return self.x + self.width / 2; }
        public function centreY(): int { return self.y + self.height / 2; }

        // Two rooms overlap if neither is entirely to one side of the other.
        public function touches(other: Room, margin: int): bool
        {
            if (self.x + self.width + margin <= other.x) { return false; }
            if (other.x + other.width + margin <= self.x) { return false; }
            if (self.y + self.height + margin <= other.y) { return false; }
            if (other.y + other.height + margin <= self.y) { return false; }
            return true;
        }
    }

    // A floor of the dungeon, generated from a seed. The same seed is the same floor, every run and on
    // every machine - which is what makes a game testable at all.
    public class Dungeon
    {
        public const width: int = 48;
        public const height: int = 24;

        private tiles: byte[];
        private _rooms: List<Room>;
        private random: Random;

        public Dungeon(seed: long)
        {
            self.random = new Random(seed);
            self.tiles = new byte[Dungeon.width * Dungeon.height];
            self._rooms = new List<Room>();
            self.carve();
        }

        public function rooms(): List<Room> { return self._rooms; }

        public function at(x: int, y: int): Tile
        {
            if (x < 0 || y < 0 || x >= Dungeon.width || y >= Dungeon.height) { return Tile.Wall; }
            return (Tile)self.tiles[y * Dungeon.width + x];
        }

        public function set(x: int, y: int, tile: Tile)
        {
            if (x < 0 || y < 0 || x >= Dungeon.width || y >= Dungeon.height) { return; }
            self.tiles[y * Dungeon.width + x] = (byte)tile;
        }

        public function walkable(x: int, y: int): bool { return self.at(x, y) != Tile.Wall; }

        private function carve()
        {
            // Rooms, rejecting any that touches one already placed.
            for (let attempt = 0; attempt < 60; attempt = attempt + 1)
            {
                let room: Room;
                room.width = self.random.range(4, 9);
                room.height = self.random.range(3, 6);
                room.x = self.random.range(1, Dungeon.width - room.width - 1);
                room.y = self.random.range(1, Dungeon.height - room.height - 1);

                let clear = true;
                for (let i = 0; i < self._rooms.count(); i = i + 1)
                {
                    if (room.touches(self._rooms[i], 1)) { clear = false; }
                }
                if (!clear) { continue; }

                for (let y = room.y; y < room.y + room.height; y = y + 1)
                {
                    for (let x = room.x; x < room.x + room.width; x = x + 1) { self.set(x, y, Tile.Floor); }
                }
                self._rooms.add(room);
            }

            // Corridors, joining each room to the one before it. An L: across, then down.
            for (let i = 1; i < self._rooms.count(); i = i + 1)
            {
                const from = self._rooms[i - 1];
                const to = self._rooms[i];
                let x = from.centreX();
                let y = from.centreY();
                while (x != to.centreX())
                {
                    self.set(x, y, Tile.Floor);
                    x = x + (to.centreX() > x ? 1 : -1);
                }
                while (y != to.centreY())
                {
                    self.set(x, y, Tile.Floor);
                    y = y + (to.centreY() > y ? 1 : -1);
                }
                self.set(x, y, Tile.Door);
            }

            // A chest in every third room, past the first.
            for (let i = 1; i < self._rooms.count(); i = i + 1)
            {
                if (i % 3 != 0) { continue; }
                self.set(self._rooms[i].centreX(), self._rooms[i].centreY(), Tile.Chest);
            }
        }

        // How much of the floor is reachable from a point. A flood fill, which is also the proof that
        // the corridors actually joined the rooms.
        public function reachable(fromX: int, fromY: int): int
        {
            const seen = new bool[Dungeon.width * Dungeon.height];
            const queue = new List<int>();
            queue.add(fromY * Dungeon.width + fromX);
            seen[fromY * Dungeon.width + fromX] = true;

            let count = 0;
            let head = 0;
            while (head < queue.count())
            {
                const cell = queue[head];
                head = head + 1;
                count = count + 1;
                const cx = cell % Dungeon.width;
                const cy = cell / Dungeon.width;
                for (let step = 0; step < 4; step = step + 1)
                {
                    const nx = cx + (step == 0 ? 1 : (step == 1 ? -1 : 0));
                    const ny = cy + (step == 2 ? 1 : (step == 3 ? -1 : 0));
                    if (!self.walkable(nx, ny)) { continue; }
                    const index = ny * Dungeon.width + nx;
                    if (seen[index]) { continue; }
                    seen[index] = true;
                    queue.add(index);
                }
            }
            return count;
        }
    }
}
