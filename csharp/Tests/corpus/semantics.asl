module Example
{
    import { Exception, DivideByZeroException, NullReferenceException,
             OutOfRangeException, InvalidCastException } from System;

    // The behaviour a language has to get right and that a benchmark never touches: which method a
    // call reaches, what a cast promises, what a failure does, and what the bit operations produce.
    //
    // Every line here was written because it was WRONG at some point. An override was called on the
    // static type, so polymorphism stopped at the first subclass. A cast checked nothing, so an object
    // could be used as a class it was not. A division by zero was uncatchable and reported as a bug in
    // the compiler. None of it showed up in a benchmark, and none of it showed up in the tests either -
    // the opcodes were never executed by anything.

    public class Shape { public virtual function name(): string { return "shape"; } public virtual function sides(): int { return 0; } }
    public class Polygon extends Shape { public override function name(): string { return "polygon"; } public override function sides(): int { return 3; } }
    public class Square extends Polygon { public override function name(): string { return "square"; } public override function sides(): int { return 4; } }
    public class Circle extends Shape { public override function name(): string { return "circle"; } }

    public struct Point { public x: int; public y: int; }

    public class Program
    {
        // Nothing constant-folds through a call, so these really run.
        public static function and(a: int, b: int): int { return a & b; }
        public static function or(a: int, b: int): int { return a | b; }
        public static function xor(a: int, b: int): int { return a ^ b; }
        public static function shl(a: int, b: int): int { return a << b; }
        public static function shr(a: int, b: int): int { return a >> b; }
        public static function andL(a: long, b: long): long { return a & b; }
        public static function shlL(a: long, b: long): long { return a << b; }
        public static function shrL(a: long, b: long): long { return a >> b; }
        public static function neg(a: int): int { return -a; }
        public static function negD(a: double): double { return -a; }

        public static function get(which: int): Shape
        {
            if (which == 0) { return new Square(); }
            if (which == 1) { return new Polygon(); }
            return new Circle();
        }

        public static function twin(p: Point): Point { return p; }
        public static function zero(): int { return 0; }
        public static function empty(): int[] { return new int[2]; }
        public static function nothing(): string { return null; }

        public static function escapes(trail: string[])
        {
            try { throw new Exception("from inside"); }
            finally { trail[0] = "finally ran"; }
        }

        public static function run(): string
        {
            let report = "";

            // ---- virtual dispatch through every level ----------------------------------------------
            const a = Program.get(0);
            const b: Polygon = (Polygon)Program.get(0);
            const c = Program.get(2);
            report = report + "dispatch " + a.name() + "/" + a.sides()
                      + " " + b.name() + "/" + b.sides()
                      + " " + c.name() + "/" + c.sides() + "\n";

            // ---- is, as, and a checked cast --------------------------------------------------------
            const circle = Program.get(2);
            report = report + "is " + (circle is Polygon) + " " + (circle is Shape)
                      + " as " + ((circle as Polygon) == null) + "\n";

            let cast = "";
            try { const wrong: Polygon = (Polygon)circle; cast = "no throw " + wrong.name(); }
            catch (InvalidCastException e) { cast = "InvalidCastException"; }
            report = report + "cast " + cast + "\n";

            // ---- the four faults the machine raises, all catchable ---------------------------------
            let faults = "";
            try { const n = 10 / Program.zero(); faults = faults + "none "; }
            catch (DivideByZeroException e) { faults = faults + "DivideByZero "; }
            try { const n = Program.nothing().length; faults = faults + "none "; }
            catch (NullReferenceException e) { faults = faults + "NullReference "; }
            try { const n = Program.empty()[5]; faults = faults + "none "; }
            catch (OutOfRangeException e) { faults = faults + "OutOfRange "; }
            try { throw new Exception("explicit"); }
            catch (Exception e) { faults = faults + "Exception"; }
            report = report + "faults " + faults + "\n";

            // ---- a finally that runs while an exception leaves the function ------------------------
            const trail = new string[1];
            trail[0] = "finally did not run";
            let escaped = "";
            try { Program.escapes(trail); }
            catch (Exception e) { escaped = "caught outside"; }
            report = report + "unwind " + trail[0] + ", " + escaped + "\n";

            // ---- bitwise and shifts, on values the compiler cannot see through ---------------------
            report = report + "bits " + Program.and(240, 60) + " " + Program.or(240, 15)
                      + " " + Program.xor(255, 15) + " " + Program.shl(1, 10)
                      + " " + Program.shr(4096, 4) + " " + Program.neg(48) + "\n";
            report = report + "bits64 " + Program.andL(280375465082880, 1099494850815)
                      + " " + Program.shlL(1, 40) + " " + Program.shrL(-1024, 3)
                      + " " + Program.negD(0.125) + "\n";

            // ---- strings compare by what they hold, not by address ---------------------------------
            const left = "ab";
            const right = "a";
            report = report + "strings " + (left == right + "b") + " " + (left != right + "b")
                      + " " + ("" == "") + "\n";

            // ---- a struct is a value ---------------------------------------------------------------
            let p: Point;
            p.x = 3;
            p.y = 4;
            const q = Program.twin(p);
            q.x = 99;
            report = report + "struct " + p.x + p.y + " " + q.x + q.y;
            return report;
        }
    }
}
