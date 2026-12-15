module Example
{
    // Delegates, anonymous methods, and what ASL's capture-by-value actually buys.
    public type Transform = (value: int) => int;
    public type Sink = (line: string) => void;
    public type Predicate = (value: int) => bool;

    public class Accumulator
    {
        // A closure cannot write an outer local, so accumulating goes through a field. This is the
        // restriction capture-by-value costs, and the answer to it.
        private total: int;
        public function sum(): int { return self.total; }
        public function add(value: int) { self.total = self.total + value; }
    }

    public class Pipeline
    {
        // A delegate as a field, so it survives past the method that made it.
        private step: Transform;
        public Pipeline(step: Transform) { self.step = step; }
        public function apply(value: int): int { return self.step(value); }
    }

    public class Program
    {
        // A delegate as a parameter, called back once per element.
        public static function fold(values: int[], f: Transform): int
        {
            let total = 0;
            foreach (const v in values) { total = total + f(v); }
            return total;
        }

        // A delegate as a return type: the closure outlives the frame that created it.
        public static function adder(amount: int): Transform
        {
            return (value: int) => { return value + amount; };
        }

        public static function countMatching(values: int[], p: Predicate): int
        {
            let n = 0;
            foreach (const v in values) { if (p(v)) { n = n + 1; } }
            return n;
        }

        public static function run(): string
        {
            let text = "";

            // The plainest one: a delegate over an anonymous method, called directly.
            const twice: Transform = (value: int) => { return value * 2; };
            text = text + "direct=" + twice(21) + "\n";

            // A capture, read from the enclosing method.
            const factor = 10;
            const scaled: Transform = (value: int) => { return value * factor; };
            text = text + "capture=" + scaled(7) + "\n";

            // Two closures over the same variable, each with its own copy of it.
            const plus: Transform = (value: int) => { return value + factor; };
            text = text + "two=" + scaled(2) + "," + plus(2) + "\n";

            const values = new int[4];
            values[0] = 1; values[1] = 2; values[2] = 3; values[3] = 4;
            text = text + "fold=" + fold(values, twice) + "\n";

            // The closure escapes: `amount` is gone by the time this runs.
            const addFive = adder(5);
            text = text + "escaped=" + addFive(37) + "\n";

            // Held in a field, called much later.
            const p = new Pipeline(addFive);
            text = text + "field=" + p.apply(100) + "\n";

            text = text + "predicate=" + countMatching(values, (value: int) => { return value > 2; }) + "\n";

            // An array of delegates, each closing over its own loop value. The loop variable itself
            // cannot be captured - it is assigned after the closure copies it, which is the rule - so the
            // capture is a fresh variable per iteration; capturing `i` itself, which would make every
            // closure see 3, does not compile.
            const steps = new Transform[3];
            for (let i = 0; i < 3; i = i + 1)
            {
                const step = i;
                steps[i] = (value: int) => { return value + step; };
            }
            text = text + "loop=" + steps[0](0) + "," + steps[1](0) + "," + steps[2](0) + "\n";

            // `self` is captured like any other value - here through a method that has one.
            const acc = new Accumulator();
            const record: Sink = (line: string) => { acc.add(line.length); };
            record("abc");
            record("de");
            text = text + "captured-object=" + acc.sum() + "\n";

            // A delegate over a named method rather than an anonymous one.
            const named: Transform = negate;
            text = text + "method-group=" + named(8);
            return text;
        }

        public static function negate(value: int): int { return 0 - value; }
    }
}
