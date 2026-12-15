namespace ASL.Tests.Language;

/// <summary>Enums, user operators and indexers: flags combined and tested, a switch over an enum, an enum printed and
/// converted, operators and conversions a type declares, indexers of one and several indices on classes and structs.
/// Each case returns what it computed.</summary>
public class OperatorTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["indexer_name_first_all_indices_typed_and_any"] = ("7 9 14", """
            class Grid
            {
                private cells = new int[4];
                public self[x: int, y: int]: int
                {
                    get { return self.cells[x * 2 + y]; }
                    set { self.cells[x * 2 + y] = value; }
                }
            }
            class Line
            {
                private cell = 0;
                public self[i: int]: int { get { return self.cell + i; } set { self.cell = value - i; } }
            }
            const grid = new Grid();
            grid[1, 0] = 7;
            const loose: any = grid;
            loose[0, 1] = 9;
            const line: any = new Line();
            line[3] = 14;
            return loose[1, 0] + " " + grid[0, 1] + " " + line[3];
            """),
        ["operator_return_type_after_parameters"] = ("7 11", """
            struct Vec
            {
                public x: int;
                public Vec(x: int) { self.x = x; }
                public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x); }
                public function plus(other: Vec): int { return (self + other).x; }
            }
            const left = new Vec(3);
            const loose: any = left;
            return (left + new Vec(4)).x + " " + loose.plus(new Vec(8));
            """),
        ["conversion_target_type_after_parameters"] = ("5 44 5 44", """
            class Money
            {
                public amount: int;
                public Money(amount: int) { self.amount = amount; }
                public static implicit operator(m: Money): int { return m.amount; }
                public static explicit operator(m: Money): byte { return (byte)m.amount; }
                public function whole(): int { return self; }
                public function narrow(): byte { return (byte)self; }
            }
            const small = new Money(5);
            const large = new Money(300);
            const looseSmall: any = small;
            const looseLarge: any = large;
            const implicitValue: int = small;
            return implicitValue + " " + (byte)large + " " + looseSmall.whole() + " " + looseLarge.narrow();
            """),
        ["operator_numeric_fallback_preserves_reference_equality"] = ("false true true true", """
            class Money
            {
                public cents: int;
                public Money(c: int) { self.cents = c; }
                public static implicit operator(m: Money): int { return m.cents; }
            }
            const m = new Money(5);
            return "" + (m == new Money(5)) + " " + (m == m) + " " + (m == 5) + " " + (m < 6);
            """),
        ["operators_require_both_operands_to_fit"] = ("12 12 7 3 100", """
            class Money
            {
                public cents: int;
                public Money(c: int) { self.cents = c; }
                public static implicit operator(m: Money): int { return m.cents; }
                public static operator +(a: Money, b: Money): Money { return new Money(100); }
                public static operator -(a: Money, b: Money): Money { return new Money(100); }
            }
            const m = new Money(5);
            return "" + (m + 7) + " " + (7 + m) + " " + (m + 2L) + " " + (m - 2) + " " + (int)(m + m);
            """),
        ["operators_convert_the_operands_they_take"] = ("7.5 9 11", """
            class Amount
            {
                public static operator +(a: Amount, b: double): double { return b + 0.5; }
                public static operator *(a: Amount, b: Amount): int { return 99; }
                public static operator *(a: Amount, b: int): int { return b + 2; }
            }
            class Other
            {
                public static operator *(a: Amount, b: Other): int { return 11; }
            }
            const a = new Amount();
            return "" + (a + 7) + " " + (a * 7) + " " + (a * new Other());
            """),
        ["o01_flags_combined_and_tested"] = ("5 true false 4 7", """
            flags P { None = 0, A = 1, B = 2, C = 4 }
            let p = P.A | P.C;
            const hasA = (p & P.A) == P.A;
            const hasB = (p & P.B) != P.None;
            const five = (int)p;
            p ^= P.A;
            const four = (int)p;
            p |= P.A | P.B;
            return "" + five + " " + hasA + " " + hasB + " " + four + " " + (int)p;
            """),
        ["o02_switch_over_an_enum"] = ("r g other g", """
            enum Color { Red, Green, Blue }
            function name(c: Color): string { switch (c) { case Color.Red: return "r"; case Color.Green: return "g"; default: return "other"; } }
            const pick = Color.Green;
            const short = pick switch { Color.Red => "r", Color.Green => "g", _ => "?" };
            return name(Color.Red) + " " + name(Color.Green) + " " + name(Color.Blue) + " " + short;
            """),
        ["o03_enums_printed_and_converted"] = ("Green 2 Green 5000000000 true", """
            enum Color { Red, Green, Blue }
            enum Big: long { Small = 1, Huge = 5000000000 }
            const back = (Color)1;
            return "" + Color.Green + " " + (int)Color.Blue + " " + back + " " + (long)Big.Huge + " " + (Color.Blue > Color.Red);
            """),
        ["o04_operators_a_struct_declares"] = ("(4,6) (2,2) (3,6) true false true", """
            struct Vec
            {
                public x: int; public y: int;
                public Vec(x: int, y: int) { self.x = x; self.y = y; }
                public static operator +(a: Vec, b: Vec): Vec { return new Vec(a.x + b.x, a.y + b.y); }
                public static operator -(a: Vec, b: Vec): Vec { return new Vec(a.x - b.x, a.y - b.y); }
                public static operator *(a: Vec, k: int): Vec { return new Vec(a.x * k, a.y * k); }
                public static operator ==(a: Vec, b: Vec): bool { return a.x == b.x && a.y == b.y; }
                public static operator !=(a: Vec, b: Vec): bool { return !(a == b); }
                public static operator <(a: Vec, b: Vec): bool { return a.x * a.x + a.y * a.y < b.x * b.x + b.y * b.y; }
                public static operator >(a: Vec, b: Vec): bool { return b < a; }
                public override function toString(): string { return "(" + self.x + "," + self.y + ")"; }
            }
            const a = new Vec(1, 2);
            const b = new Vec(3, 4);
            let c = a;
            c += a;
            return "" + (a + b) + " " + (b - a) + " " + (a * 3) + " " + (c == a * 2) + " " + (a != a) + " " + (a < b);
            """),
        ["o05_conversions_a_type_declares"] = ("250 7", """
            struct Money
            {
                public cents: int;
                public Money(c: int) { self.cents = c; }
                public static implicit operator(m: Money): int { return m.cents; }
                public static explicit operator(m: Money): byte { return (byte)(m.cents / 100); }
                public static operator +(a: Money, b: Money): Money { return new Money(a.cents + b.cents); }
            }
            const m = new Money(200) + new Money(50);
            const whole: int = m;
            const big = new Money(700);
            const small = (byte)big;
            return "" + whole + " " + small;
            """),
        ["o06_an_indexer_on_a_class"] = ("10 30 3", """
            class Bag
            {
                private items = new int[3];
                public self[i: int]: int { public get { return self.items[i]; } public set { self.items[i] = value * 10; } }
                public function count(): int { return self.items.length; }
            }
            const b = new Bag();
            b[0] = 1;
            b[2] = 3;
            return "" + b[0] + " " + b[2] + " " + b.count();
            """),
        ["o07_an_indexer_of_two_indices"] = ("5 8 0", """
            class Grid
            {
                private cells = new int[9];
                public self[r: int, c: int]: int { public get { return self.cells[r * 3 + c]; } public set { self.cells[r * 3 + c] = value; } }
            }
            const g = new Grid();
            g[1, 1] = 5;
            g[2, 0] = 8;
            return "" + g[1, 1] + " " + g[2, 0] + " " + g[0, 0];
            """),
        ["o08_an_indexer_on_a_struct_and_by_text"] = ("7 9 none", """
            import { Map } from System.Collections;
            struct Pair
            {
                public a: int; public b: int;
                public Pair(a: int, b: int) { self.a = a; self.b = b; }
                public self[i: int]: int { public get { return i == 0 ? self.a : self.b; } }
            }
            class Names
            {
                private map = new Map<string, string>();
                public self[key: string]: string { public get { return self.map.has(key) ? self.map[key] : "none"; } public set { self.map[key] = value; } }
            }
            const p = new Pair(7, 9);
            const n = new Names();
            n["x"] = "set";
            return "" + p[0] + " " + p[1] + " " + n["y"];
            """),
        ["o09_compound_assignment_through_an_indexer"] = ("15 6", """
            class Box
            {
                private v = new int[2];
                public self[i: int]: int { public get { return self.v[i]; } public set { self.v[i] = value; } }
            }
            const b = new Box();
            b[0] = 5;
            b[0] += 10;
            b[1] = 5;
            b[1]++;
            return "" + b[0] + " " + b[1];
            """),
    };
}
