module Example
{
    // The four every type inherits, plus typeof, is/as, and the conversions between built-in types.
    public class Plain { public n: int; }

    public class Point
    {
        public x: int;
        public y: int;
        public Point(x: int, y: int) { self.x = x; self.y = y; }
        public override function toString(): string { return "Point(" + self.x + "," + self.y + ")"; }
        public override function equals(other): bool
        {
            const p = other as Point;
            if (p == null) { return false; }
            return p.x == self.x && p.y == self.y;
        }
        public override function getHashCode(): int { return self.x * 31 + self.y; }
    }

    public enum Colour { red = 0, green = 1, blue = 2 }

    public class Program
    {
        public static function run(): string
        {
            let text = "";

            // ToString: overridden, and the default.
            const a = new Point(1, 2);
            const b = new Point(1, 2);
            const c = new Point(9, 9);
            const plain = new Plain();
            text = text + "ToString=" + a.toString() + "," + plain.toString() + "\n";

            // Equals: overridden means by value; the default is identity.
            text = text + "Equals=" + a.equals(b) + "," + a.equals(c) + "," + a.equals(plain) + "\n";
            const other = new Plain();
            text = text + "identity=" + plain.equals(plain) + "," + plain.equals(other) + "\n";

            // GetHashCode: equal values must hash equally.
            text = text + "hash=" + (a.getHashCode() == b.getHashCode()) + ","
                        + (a.getHashCode() == c.getHashCode()) + "\n";

            // GetType, and typeof, and that they are the same handle.
            text = text + "type=" + a.getType().name + "," + a.getType().qualifiedName + "\n";
            text = text + "typeof=" + (a.getType() == typeof(Point)) + ","
                        + (a.getType() == typeof(Plain)) + "\n";
            text = text + "typeofPrim=" + (typeof(int) == typeof(int)) + ","
                        + (typeof(int) == typeof(long)) + "\n";

            // is and as, including the failing cases.
            const boxed = a;
            text = text + "is=" + (boxed is Point) + "," + (boxed is Plain) + "\n";
            const back = boxed as Point;
            const wrong = boxed as Plain;
            text = text + "as=" + (back != null) + "," + (wrong == null) + "\n";

            // Enums are their backing value, and convert explicitly.
            const col = Colour.blue;
            text = text + "enum=" + col + "," + (int)col + "," + (col == Colour.blue) + "\n";

            // Numeric conversions: widening is implicit, narrowing is a cast, and truncation is truncation.
            const i = 7;
            const l: long = i;
            const d = 2.75;
            const truncated: int = (int)d;
            const small: byte = (byte)300;
            const ch = 'A';
            text = text + "convert=" + l + "," + truncated + "," + small + "," + (int)ch + "\n";

            // Strings: Length in characters, indexing, and concatenation of every kind.
            const s = "caf" + "é";
            text = text + "string=" + s.length + "," + (int)s[3] + "," + ("n=" + 4 + "," + true + "," + 1.5);
            return text;
        }
    }
}
