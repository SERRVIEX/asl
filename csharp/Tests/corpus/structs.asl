module Example
{
    // Value semantics under load. Every assignment and every by-value argument is a copy, and this counts
    // how much that costs when there are a lot of them.
    //
    // Value types: each assignment copies, where a class would share one object - a different program,
    // not a slower one.
    public struct Point
    {
        public x: int;
        public y: int;

        public static operator +(a: Point, b: Point): Point
        {
            let r: Point;
            r.x = a.x + b.x;
            r.y = a.y + b.y;
            return r;
        }
    }

    public class Program
    {
        // Taken by value, so the callee's copy is its own and the caller never sees the change.
        public static function consume(p: Point, bump: int): long
        {
            p.x = p.x + bump;
            return p.x + p.y;
        }

        public static function run(): string
        {
            let origin: Point;
            origin.x = 3;
            origin.y = 4;

            let copies: long = 0;
            for (let i = 0; i < 300000; i++)
            {
                const moved = origin;
                moved.x = moved.x + i;
                moved.y = moved.y - i;
                copies += moved.x + moved.y;
            }

            let passed: long = 0;
            for (let i = 0; i < 200000; i++) { passed += consume(origin, i); }

            let running: Point;
            running.x = 0;
            running.y = 0;
            let step: Point;
            step.x = 1;
            step.y = 2;
            for (let i = 0; i < 200000; i++) { running = running + step; }

            // origin must be untouched by any of it, or the copies were not copies.
            return "copies=" + copies + "\n" + "passed=" + passed + "\n" +
                   "operator=" + running.x + "," + running.y + "\n" +
                   "origin=" + origin.x + "," + origin.y;
        }
    }
}
