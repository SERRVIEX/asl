// A float is 32 bits wherever it is: every result is rounded to one before anything else uses it. Each is printed as a
// double, whose digits show the last bit.
module Example
{
    struct Vec
    {
        x: float; y: float; z: float;
        public function length2(): float { return self.x * self.x + self.y * self.y + self.z * self.z; }
        public function scale(by: float) { self.x *= by; self.y *= by; self.z *= by; }
    }

    class Body { speed: float; at: Vec; static drag: float = 0.016f; }

    class Program
    {
        static said = "";
        static function say(...values: float[]) { for (let i = 0; i < values.length; i++) { Program.said += (i == 0 ? "" : " ") + Program.text(values[i]); } Program.said += "\n"; }
        static function text(value: float): string { const wide: double = value; return $"{wide}"; }
        static function half(x: float): float { return x * 0.5f; }
        static function mix(a: float, b: float, t: float): float { return a + (b - a) * t; }
        static function bump(ref x: float, by: float) { x += by; x /= 3.0f; }
        static function fail(n: int): int { if (n > 2) { throw new Exception("stop"); } return n; }
        static function narrowed(x: double): float { return (float)x; }

        static function arithmetic()
        {
            const a = 0.1f; const b = 0.7f; const c = -3.3f;
            Program.say(a + b, a - b, a * b, a / b, b % a, -a);
            Program.say(a + b * c, a * b - c, (a + b) / c, c % b, -(a - b) * c);
            Program.say(Program.half(b), Program.mix(a, b, 0.3f), Program.narrowed(0.1), Program.narrowed(1.0 / 3.0));
            let x = 1.1f; x++; x *= 1.1f; x -= 0.3f; x--; Program.say(x);
        }

        static function sums()
        {
            let sum = 0.0f; let product = 1.0f; let left = 101.0f; let wide = 0.0;
            for (let i = 1; i <= 1000; i++)
            {
                sum += 0.1f;
                product *= 1.0001f;
                left -= sum * 0.016f;
                wide += sum;
            }
            Program.say(sum, product, left);
            Program.said += $"{wide}\n";

            // What a float holds no more: one added to 2^24 is lost
            let big = 16777216.0f; for (let i = 0; i < 10; i++) { big += 1.0f; } Program.say(big);
        }

        static function edges()
        {
            let big = 1.0e38f; const zero = 0.0f;
            for (let i = 0; i < 3; i++) { big *= 10.0f; }
            const none = zero / zero;
            Program.say(big, -big, none, big - big, 1.0f / -big);
            Program.said += $"{none == none} {none < 1.0f} {none != none} {big > 1.0e38f} {1.0f / (-zero) < 0.0f}\n";

            // Down through the smallest ones, until nothing is left
            let small = 1.0f; let steps = 0; while (small > 0.0f) { small *= 0.1f; steps++; } Program.said += $"{steps}\n";
            let least = 1.0f; for (let i = 0; i < 140; i++) { least *= 0.5f; } Program.say(least * 1.0e30f, least * 0.3f * 1.0e38f);
        }

        static function mixed()
        {
            const f = 0.1f; const d = 0.1; const n = 16777217;
            const asFloat: float = (float)n;
            Program.said += $"{f + d} {f * d} {d - f} {f == d} {(double)(f * 3.0f)} {f * 3.0}\n";
            Program.say(f + 3, f * 7, asFloat, (float)(f + d), (float)(d * 3.0));
            Program.said += $"{(int)(f * 30.0f)} {(int)(0.7f * 10.0f)} {(long)(1.0e10f * 1.1f)}\n";

            let held = 0.3f; let wide = 0.0;
            for (let i = 0; i < 5; i++) { wide += held; held = (float)(wide * 0.7); } Program.say(held); Program.said += $"{wide}\n";
        }

        static function places()
        {
            const body = new Body(); body.speed = 2.5f; let v = new Vec(); v.x = 0.1f; v.y = 0.2f; v.z = 0.3f;
            for (let i = 0; i < 50; i++) { v.x += body.speed * Body.drag; v.scale(1.01f); body.at = v; body.speed -= body.at.y * 0.016f; }
            Program.say(v.x, v.y, v.z, v.length2(), body.speed, body.at.length2());

            const cells = new float[8]; for (let i = 0; i < cells.length; i++) { cells[i] = (float)i * 0.1f; }
            let total = 0.0f; foreach (const cell in cells) { total += cell * cell; } Program.say(total, cells[7] - cells[3]);

            let local = 1.7f; Program.bump(ref local, 0.1f); Program.bump(ref cells[2], 0.1f); Program.bump(ref body.at.y, 0.1f);
            Program.say(local, cells[2], body.at.y);

            let shared = 0.1f; const add = (by: float) => { shared += by; return shared * 0.1f; };
            Program.say(add(0.2f), add(0.4f), shared);
        }

        static function across()
        {
            // Kept over calls, a caught exception and a collection
            let kept = 0.1f; let calls = 0;
            for (let i = 0; i < 6; i++)
            {
                kept += 0.1f;
                try { calls += Program.fail(i); kept *= 1.1f; } catch (Exception e) { kept -= 0.01f; }
                kept = Program.half(kept) + kept * 0.6f;
            }
            Program.say(kept, kept * (float)calls);
            let swapA = 0.1f; let swapB = 0.2f; for (let i = 0; i < 7; i++) { const t = swapA; swapA = swapB + t; swapB = t; } Program.say(swapA, swapB);
            const picked = calls > 2 ? 0.1f : 0.2f; Program.say(picked * 3.0f, Math.sqrt(2.0f) * picked, Math.max(kept, 0.3f) * 0.1f);
        }

        public static function main(): string
        {
            Program.arithmetic(); Program.sums(); Program.edges(); Program.mixed(); Program.places(); Program.across();
            return Program.said;
        }
    }
}
