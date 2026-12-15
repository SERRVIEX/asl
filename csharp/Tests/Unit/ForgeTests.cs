namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Forge against the recorded answers (the retired interpreter's): the same functions, the same arguments, the same bits.</summary>
public class ForgeTests
{
    private const string Source = """
        module F
        {
            public static class N
            {
                public static function wrap(a: int): int
                {
                    let x = a;
                    for (let i = 0; i < 40; i = i + 1) { x = x * 31 + 7; }
                    return x;
                }

                public static function wide(a: long): long
                {
                    let x = a;
                    for (let i = 0; i < 40; i = i + 1) { x = x * 31 - i; }
                    return x;
                }

                public static function bytes(a: int): int
                {
                    let b: byte = (byte)a;
                    b = (byte)(b + 200);
                    return (int)b * 3;
                }

                public static function reals(n: int): double
                {
                    let s = 0.0;
                    for (let i = 1; i <= n; i = i + 1) { s = s + 1.0 / (double)i - (double)i * 0.25; }
                    return s;
                }

                public static function singles(n: int): double
                {
                    let s: float = (float)0.0;
                    for (let i = 0; i < n; i = i + 1) { s = s + (float)0.1; }
                    return (double)s;
                }

                public static function saturate(d: double): long
                {
                    return (long)(d * 1000000000000.0);
                }

                public static function andOr(a: int, b: int): int
                {
                    let hits = 0;
                    for (let i = -20; i < 20; i = i + 1)
                    {
                        if (i > a && i < b) { hits = hits + 1; }
                        if (i < a || i > b) { hits = hits + 100; }
                        if (!(i == a) && (i != b || a > b)) { hits = hits + 10000; }
                    }
                    return hits;
                }

                public static function loops(n: int): int
                {
                    let total = 0;
                    let i = 0;
                    while (true)
                    {
                        i = i + 1;
                        if (i > n) { break; }
                        if (i % 3 == 0) { continue; }
                        total = total + i;
                    }
                    return total;
                }

                public static function bits(a: long, b: long): long
                {
                    return ((a << 3) ^ (b >> 2)) & (a | -b);
                }

                public static function pick(a: int, b: int): int
                {
                    const m = a > b ? a - b : b - a;
                    return -m;
                }

                public static function divide(a: long, b: long): long
                {
                    return a / b * 1000 + a % b;
                }

                public static function sieve(n: int): int
                {
                    const composite = new byte[n + 1];
                    let count = 0;
                    for (let i = 2; i <= n; i = i + 1)
                    {
                        if (composite[i] != 0) { continue; }
                        count = count + 1;
                        for (let j = i * 2; j <= n; j = j + i) { composite[j] = (byte)1; }
                    }
                    const wide = new long[3];
                    wide[1] = (long)count * 4000000000;
                    const reals = new double[2];
                    reals[0] = (double)count / 3.0;
                    const narrow = new int[1];
                    narrow[0] = (int)wide[1];
                    return count + narrow[0] + (int)reals[0] + wide.length;
                }

                public static function outside(n: int): int
                {
                    const a = new int[4];
                    a[n] = 5;
                    return a[n] * 2 + a.length;
                }

                public static function switches(n: int): int
                {
                    let total = 0;
                    for (let i = -5; i < n % 50; i++)
                    {
                        switch (i)
                        {
                            case 0: total += 1; break;
                            case 1: total += 2; break;
                            case 3: total += 4; break;
                            case 7: total += 8; break;
                            default: total += 16; break;
                        }

                        switch (i * 1000)
                        {
                            case -3000: total += 100; break;
                            case 5000: total += 200; break;
                            case 999000: total += 300; break;
                            default: total -= 1; break;
                        }
                    }
                    return total;
                }

                public static function shapes(n: int): int
                {
                    const values = new int[(n < 0 ? -n : n) % 64 + 1];
                    for (let i = 0; i < values.length; i++) { values[i] = i * 7 - 20; }
                    let total = 0;
                    foreach (const v in values)
                    {
                        total += v > 0 ? (v % 2 == 0 ? v : -v) : (v == 0 ? 1000 : 3);
                    }

                    let k = 0;
                    do
                    {
                        k++;
                        total -= k;
                        const flag = !(k % 3 == 0) && k < 10;
                        total += flag ? 1 : 0;
                    } while (k < 20);
                    k--;
                    return total + k;
                }

                public static function fib(n: int): int { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

                public static function isEven(n: int): bool { return n == 0 ? true : isOdd(n - 1); }

                public static function isOdd(n: int): bool { return n == 0 ? false : isEven(n - 1); }

                public static function pick<T>(first: bool, a: T, b: T): T { return first ? a : b; }

                public static function half(x: double): double { return x / 2.0; }

                public static function filled(n: int, value: int): int[]
                {
                    const a = new int[n];
                    for (let i = 0; i < n; i++) { a[i] = value + i; }
                    return a;
                }

                public static function sumOf(a: int[]): long
                {
                    let total: long = 0;
                    foreach (const v in a) { total += v; }
                    return total;
                }

                public static function calls(n: int): long
                {
                    const m = (n < 0 ? -n : n) % 20;
                    let total: long = fib(m);
                    total += isEven(m) ? 1000 : 2000;
                    total += pick<int>(m % 2 == 0, m, -m);
                    total += pick<long>(m > 5, (long)m * 3, 7);
                    total += (long)(half((double)m) * 10.0) + (long)pick<double>(true, 0.5, 2.5);
                    total += sumOf(filled(m + 1, m));
                    return total;
                }

                public static function deep(n: int): int { return n <= 0 ? 0 : 1 + deep(n - 1); }

                public static function inside(x: double, y: double): bool
                {
                    return x * x + y * y <= 4.0 && x > -2.0;
                }
            }
        }
        """;

    private static readonly long[] Ints = [0, 1, -1, 7, 255, 256, -129, 1000, int.MaxValue, int.MinValue];

    [Theory]
    [InlineData("F.N.wrap")]
    [InlineData("F.N.wide")]
    [InlineData("F.N.bytes")]
    [InlineData("F.N.reals")]
    [InlineData("F.N.singles")]
    [InlineData("F.N.loops")]
    [InlineData("F.N.pick")]
    [InlineData("F.N.andOr")]
    [InlineData("F.N.bits")]
    [InlineData("F.N.switches")]
    [InlineData("F.N.shapes")]
    public void IntegersGiveTheRecordedAnswer(string name)
    {
        (Expected interpreter, BytecodeFunction function) = Load(name);
        using ForgeFunction forge = ForgeCompiler.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");

        foreach (long a in Ints)
        {
            foreach (long b in function.ParameterTypes.Count > 1 ? Ints : [0L])
            {
                long first = name.EndsWith("reals", StringComparison.Ordinal) || name.EndsWith("singles", StringComparison.Ordinal) || name.EndsWith("loops", StringComparison.Ordinal)
                    ? Math.Clamp(a, -5, 5000)
                    : a;
                long[] arguments = function.ParameterTypes.Count > 1 ? [first, b] : [first];
                long slow = interpreter.Execute(function, [.. arguments.Select(Value.Int)]).Bits;
                Assert.Equal(slow, forge.Run(arguments));
            }
        }
    }

    [Theory]
    [InlineData("F.N.saturate")]
    [InlineData("F.N.inside")]
    public void RealsGiveTheRecordedAnswer(string name)
    {
        (Expected interpreter, BytecodeFunction function) = Load(name);
        using ForgeFunction forge = ForgeCompiler.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");

        double[] reals = [0.0, -0.0, 0.5, -1.5, 1e300, -1e300, double.NaN, double.PositiveInfinity, 1.9999, -2.0];
        foreach (double x in reals)
        {
            foreach (double y in function.ParameterTypes.Count > 1 ? reals : [0.0])
            {
                Value[] values = function.ParameterTypes.Count > 1 ? [Value.Real2(x), Value.Real2(y)] : [Value.Real2(x)];
                long slow = interpreter.Execute(function, values).Bits;
                long[] bits = [.. values.Select(v => v.Bits)];
                Assert.Equal(slow, forge.Run(bits));
            }
        }
    }

    [Fact]
    public void ADivisionByZeroFaults()
    {
        (Expected interpreter, BytecodeFunction function) = Load("F.N.divide");
        using ForgeFunction forge = ForgeCompiler.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"not lowered: {reason}");

        long[] values = [0, 1, -1, 7, -7, long.MinValue, long.MaxValue];
        foreach (long a in values)
        {
            foreach (long b in values)
            {
                long slow = interpreter.Execute(function, Value.Int(a), Value.Int(b)).Bits;
                bool ran = forge.TryRun([a, b], out long quick);
                Assert.Equal(interpreter.Failure is null, ran);
                if (ran)
                {
                    Assert.Equal(slow, quick);
                }
            }
        }
    }

    [Fact]
    public void ArraysGiveTheRecordedAnswerAndLeaveFaultsToIt()
    {
        foreach (string name in new[] { "F.N.sieve", "F.N.outside" })
        {
            (Expected interpreter, BytecodeFunction function) = Load(name);
            using ForgeFunction forge = ForgeCompiler.Compile(function, out string? reason)
                ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");

            foreach (long n in new long[] { -1, 0, 1, 2, 3, 4, 100, 10000 })
            {
                long slow = interpreter.Execute(function, Value.Int(n)).Bits;
                bool ran = forge.TryRun([n], out long quick);
                Assert.Equal(interpreter.Failure is null, ran);
                if (ran)
                {
                    Assert.Equal(slow, quick);
                }
            }
        }
    }

    [Fact]
    public void CallsGiveTheRecordedAnswer()
    {
        (Expected interpreter, BytecodeModule module) = LoadModule();
        using var forgeModule = new ForgeModule(module);
        foreach (string name in new[] { "F.N.calls", "F.N.fib", "F.N.deep" })
        {
            BytecodeFunction function = module.Functions.First(f => f.Name == name);
            ForgeFunction forge = forgeModule.Compile(function, out string? reason)
                ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");
            foreach (long n in new long[] { -7, 0, 1, 2, 5, 9, 13, 19, 100, 20000 })
            {
                long argument = name == "F.N.fib" ? Math.Clamp(n, -1, 22) : n;
                long slow = interpreter.Execute(function, Value.Int(argument)).Bits;
                bool ran = forge.TryRun([argument], out long quick);
                // Handing a call back (calls nested too deep) is always allowed; finishing one the
                // interpreter faults on, or with another answer, never is
                if (interpreter.Failure is not null)
                {
                    Assert.False(ran);
                }

                if (ran)
                {
                    Assert.Equal(slow, quick);
                }
            }
        }
    }

    private const string Classes = """
        module C
        {
            public interface IValued
            {
                function value(): long;
            }

            public class Animal implements IValued
            {
                public legs: int;
                public age: byte;
                public weight: float;
                public wild: bool;
                public Animal(legs: int, age: int) { self.legs = legs; self.age = (byte)age; self.weight = (float)age * (float)1.5; }
                public virtual function sound(): long { return 1; }
                public function value(): long { return self.sound() * 100 + (long)self.legs + (long)self.age + (self.wild ? 7 : 0); }
            }

            public class Dog extends Animal
            {
                public tricks: long;
                public Dog(age: int, tricks: long) { super(4, age); self.tricks = tricks; }
                public override function sound(): long { return 2 + self.tricks; }
            }

            public class Puppy extends Dog
            {
                public cute: double;
                public Puppy(age: int) { super(age, 1); self.cute = (double)age / 3.0; self.wild = true; }
                public override function sound(): long { return 3 + (long)(self.cute * 10.0); }
            }

            public class Box<T>
            {
                public value: T;
                public Box(value: T) { self.value = value; }
                public function get(): T { return self.value; }
                public function put(value: T) { self.value = value; }
            }

            public class Node
            {
                public value: long;
                public next: Node;
                public Node(value: long, next: Node) { self.value = value; self.next = next; }
            }

            public class Tree
            {
                public left: Tree;
                public right: Tree;
                public depth: int;
                public Tree(depth: int)
                {
                    self.depth = depth;
                    if (depth > 0) { self.left = new Tree(depth - 1); self.right = new Tree(depth - 1); }
                }
                public function count(): long { return 1 + (self.left == null ? 0 : self.left.count()) + (self.right == null ? 0 : self.right.count()); }
            }

            public static class P
            {
                public static function zoo(n: int): long
                {
                    const m = (n < 0 ? -n : n) % 300 + 1;
                    const animals = new Animal[m];
                    for (let i = 0; i < m; i++)
                    {
                        if (i % 3 == 0) { animals[i] = new Puppy(i); }
                        else if (i % 3 == 1) { animals[i] = new Dog(i + 250, (long)i); }
                        else { animals[i] = new Animal(i % 9, i); }
                    }
                    let total: long = 0;
                    foreach (const a in animals)
                    {
                        const valued: IValued = a;
                        total += valued.value() + a.sound() + (long)a.weight;
                    }
                    return total;
                }

                public static function boxes(n: int): long
                {
                    const ints = new Box<int>(n);
                    const reals = new Box<double>((double)n * 0.25);
                    const nodes = new Box<Node>(new Node((long)n, null));
                    ints.put(ints.get() * 3);
                    reals.put(reals.get() + 1.0);
                    return (long)ints.get() + (long)(reals.get() * 100.0) + nodes.get().value;
                }

                public static function chain(n: int): long
                {
                    let head: Node = null;
                    for (let i = 0; i < (n < 0 ? -n : n) % 1000; i++) { head = new Node((long)i * 7, head); }
                    let total: long = 0;
                    while (head != null) { total += head.value; head = head.next; }
                    return total;
                }

                public static function trees(n: int): long { return new Tree((n < 0 ? -n : n) % 12).count(); }

                public static function missing(n: int): long
                {
                    const node = n > 5 ? new Node((long)n, null) : null;
                    return node.value;
                }
            }
        }
        """;

    [Fact]
    public void ClassesSurviveCollectionsEvery2Kilobytes()
    {
        int before = Sweeper.Collections;
        Sweeper.ForcedThreshold = 2 * 1024;
        try
        {
            ClassesGiveTheRecordedAnswer();
            TheLibrarysListGivesTheInterpretersAnswer();
        }
        finally
        {
            Sweeper.ForcedThreshold = null;
        }

        Assert.True(Sweeper.Collections - before > 50, $"only {Sweeper.Collections - before} collections ran");
    }

    [Fact]
    public void ClassesGiveTheRecordedAnswer()
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("c.asl", Classes));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Select(d => d.Format())));
        var module = new BytecodeModule("C");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        using var forgeModule = new ForgeModule(module);

        foreach (string name in new[] { "C.P.zoo", "C.P.boxes", "C.P.chain", "C.P.trees", "C.P.missing" })
        {
            BytecodeFunction function = module.Functions.First(f => f.Name == name);
            ForgeFunction forge = forgeModule.Compile(function, out string? reason)
                ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");
            foreach (long n in new long[] { -4, 0, 1, 3, 6, 7, 50, 299, 999 })
            {
                long slow = interpreter.Execute(function, Value.Int(n)).Bits;
                bool ran = forge.TryRun([n], out long quick);
                Assert.Equal(interpreter.Failure is null, ran);
                if (ran)
                {
                    Assert.Equal(slow, quick);
                }
            }
        }
    }

    [Fact]
    public void TheLibrarysListGivesTheInterpretersAnswer()
    {
        RuntimeLayout.Clear();
        Layout.Clear();
        var compilation = new Compilation();
        foreach (string path in Directory.GetFiles(
            Path.Combine(AppContext.BaseDirectory, "corpus/lib"), "*.asl", SearchOption.AllDirectories))
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.AddSource(new SourceFile("l.asl", """
            module L
            {
                import { List, Iterator } from System.Collections;

                public class Item
                {
                    public weight: long;
                    public Item(weight: long) { self.weight = weight; }
                }

                public static class P
                {
                    public static function ints(n: int): long
                    {
                        const list = new List<int>();
                        for (let i = 0; i < (n < 0 ? -n : n) % 5000; i++) { list.add(i * 3 - 7); }
                        let total: long = 0;
                        foreach (const v in list) { total += v; }
                        for (let i = 0; i < list.count(); i++) { total += list.get(i) * 2; }
                        if (list.count() > 2) { list.set(1, 99); list.removeAt(0); total += list.get(0); }
                        return total + list.count();
                    }

                    public static function items(n: int): long
                    {
                        const items = new List<Item>();
                        for (let i = 0; i < (n < 0 ? -n : n) % 3000; i++) { items.add(new Item((long)i * 11)); }
                        let total: long = 0;
                        foreach (const item in items) { total += item.weight; }
                        const it = items.getIterator();
                        while (it.next()) { total -= it.current().weight / 2; }
                        return total;
                    }

                    public static function reals(n: int): long
                    {
                        const reals = new List<double>();
                        for (let i = 0; i < (n < 0 ? -n : n) % 2000; i++) { reals.add((double)i * 0.5); }
                        let total = 0.0;
                        foreach (const r in reals) { total += r; }
                        return (long)(total * 4.0);
                    }

                    public static function outOfRange(n: int): long
                    {
                        const list = new List<int>();
                        list.add(n);
                        return list.get(n);
                    }
                }
            }
            """));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())));
        var module = new BytecodeModule("L");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        using var forgeModule = new ForgeModule(module);

        foreach (string name in new[] { "L.P.ints", "L.P.items", "L.P.reals", "L.P.outOfRange" })
        {
            BytecodeFunction function = module.Functions.First(f => f.Name == name);
            ForgeFunction forge = forgeModule.Compile(function, out string? reason)
                ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");
            foreach (long n in new long[] { -3, 0, 1, 2, 3, 17, 1000, 4999 })
            {
                long slow = interpreter.Execute(function, Value.Int(n)).Bits;
                bool ran = forge.TryRun([n], out long quick);
                Assert.Equal(interpreter.Failure is null, ran);
                if (ran)
                {
                    Assert.Equal(slow, quick);
                }
            }
        }
    }

    private const string Texts = """
        module T
        {
            public enum Colour { Red, Green = 5, Blue }

            public static class P
            {
                // A hash of a string, so every piece of text built is checked in one number
                private static function mix(hash: long, text: string): long
                {
                    let h = hash * 31 + (long)text.length;
                    for (let i = 0; i < text.length; i++) { h = h * 131 + (long)text[i]; }
                    return h;
                }

                public static function build(n: int): long
                {
                    const s = "n=" + n;
                    let h = mix(0, s);
                    h = mix(h, s + "|" + (n > 3) + "|" + 'x' + "|" + (long)n * 1000000000);
                    h = mix(h, "" + (double)n / 3.0 + " " + (1.0 / 0.0) + " " + (0.0 / 0.0) + " " + (double)n);
                    h = mix(h, "" + (Colour)(n % 7) + "," + Colour.Green);
                    const nothing: string = null;
                    h = mix(h, "[" + nothing + "]");
                    h = mix(h, "héllo 😀 wörld".toUpper() + "MiXeD".toLower() + "  trim me  ".trim());
                    h = mix(h, "😀abc😀".substring(n % 4, 3) + "abcabc".replace("b", "XY"));
                    h += (long)"hello world".indexOf("o w") * 7 + ("hello".contains("ell") ? 1 : 0) + ("hello".startsWith("he") ? 2 : 0) + ("hello".endsWith("lo") ? 4 : 0);
                    const parts = ("a,bb,,ccc," + n).split(",");
                    h += (long)parts.length;
                    h = mix(h, "-".join(parts));
                    h += (long)"a😀b".length * 10 + (long)"a😀b"[1] + (long)"a😀b".charAt(5);
                    const letters: char[] = (char[])"dcba";
                    letters[0] = 'z';
                    h = mix(h, (string)letters);
                    h += (s == "n=" + n ? 100 : 0) + (s != "x" ? 1000 : 0) + (nothing == null ? 7 : 0) + (nothing == "" ? 9 : 0);
                    h += (long)s.getHashCode() % 1000 + ("same".equals("sa" + "me") ? 3 : 0) + ((long)n).toString().length;
                    return h;
                }

                public static function outOfRange(n: int): int { const s = "abc"; return (int)s[n]; }
            }
        }
        """;

    [Fact]
    public void StringsGiveTheRecordedAnswer()
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("t.asl", Texts));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())));
        var module = new BytecodeModule("T");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        using var forgeModule = new ForgeModule(module);

        foreach (long? threshold in new long?[] { null, 2 * 1024 })
        {
            Sweeper.ForcedThreshold = threshold;
            try
            {
                foreach (string name in new[] { "T.P.build", "T.P.outOfRange" })
                {
                    BytecodeFunction function = module.Functions.First(f => f.Name == name);
                    ForgeFunction forge = forgeModule.Compile(function, out string? reason)
                        ?? throw new Xunit.Sdk.XunitException($"{name} not lowered: {reason}");
                    foreach (long n in new long[] { -2, 0, 1, 2, 3, 4, 7, 12, 100 })
                    {
                        long slow = interpreter.Execute(function, Value.Int(n)).Bits;
                        bool ran = forge.TryRun([n], out long quick);
                        Assert.Equal(interpreter.Failure is null, ran);
                        if (ran)
                        {
                            Assert.Equal(slow, quick);
                        }
                    }
                }
            }
            finally
            {
                Sweeper.ForcedThreshold = null;
            }
        }
    }

    [Fact]
    public void StaticsGiveTheRecordedAnswerAndLast()
    {
        RuntimeLayout.Clear();
        Layout.Clear();
        var compilation = new Compilation();
        foreach (string path in Directory.GetFiles(
            Path.Combine(AppContext.BaseDirectory, "corpus/lib"), "*.asl", SearchOption.AllDirectories))
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.AddSource(new SourceFile("s.asl", """
            module S
            {
                import { List } from System.Collections;

                public class Cell
                {
                    public value: long;
                    public next: Cell;
                    public Cell(value: long, next: Cell) { self.value = value; self.next = next; }
                }

                public static class Counter
                {
                    public static count: int = 7;
                    public static small: byte = (byte)250;
                    public static scale: double = 1.5;
                    public static label: string = "start";
                    public static totals: long[] = new long[4];
                    public static chain: Cell = null;
                    public static log: List<string> = new List<string>();
                }

                public static class P
                {
                    public static function step(n: int): long
                    {
                        Counter.count += n;
                        Counter.small = (byte)(Counter.small + 3);
                        Counter.scale *= 1.25;
                        Counter.label = Counter.label + n;
                        Counter.totals[(n < 0 ? -n : n) % 4] += (long)n * 10;
                        for (let i = 0; i < 50; i++) { Counter.chain = new Cell((long)i + (long)n, Counter.chain); }
                        Counter.log.add("step " + n);
                        let sum: long = 0;
                        for (let c = Counter.chain; c != null; c = c.next) { sum += c.value; }
                        return (long)Counter.count * 1000 + (long)Counter.small + (long)(Counter.scale * 100.0)
                            + (long)Counter.label.length * 7 + Counter.totals[1] + sum + (long)Counter.log.count();
                    }
                }
            }
            """));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())));
        var module = new BytecodeModule("S");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        using var forgeModule = new ForgeModule(module);
        forgeModule.InitializeStatics(compilation);

        BytecodeFunction function = module.Functions.First(f => f.Name == "S.P.step");
        ForgeFunction forge = forgeModule.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"not lowered: {reason}");
        Sweeper.ForcedThreshold = 2 * 1024;
        try
        {
            foreach (long n in new long[] { 1, 2, -3, 5, 0, 9, 4, 4, 13, -1 })
            {
                long slow = interpreter.Execute(function, Value.Int(n)).Bits;
                Assert.True(forge.TryRun([n], out long quick));
                Assert.Equal(slow, quick);
            }
        }
        finally
        {
            Sweeper.ForcedThreshold = null;
        }
    }

    [Fact]
    public void ExceptionsGiveTheRecordedAnswer()
    {
        RuntimeLayout.Clear();
        Layout.Clear();
        var compilation = new Compilation();
        foreach (string path in Directory.GetFiles(
            Path.Combine(AppContext.BaseDirectory, "corpus/lib"), "*.asl", SearchOption.AllDirectories))
        {
            compilation.AddSource(new SourceFile(Path.GetFileName(path), File.ReadAllText(path)));
        }

        compilation.AddSource(new SourceFile("e.asl", """
            module E
            {
                import { Exception, OutOfRangeException, NullReferenceException, DivideByZeroException, InvalidCastException } from System;

                public class Broken extends Exception
                {
                    public code: int;
                    public Broken(message: string, code: int) { super(message); self.code = code; }
                }

                public class Node { public next: Node; public value: int; }

                public class Animal { }

                public class Cat extends Animal { }

                public class Dog extends Animal { }

                public static class P
                {
                    private static log: string = "";

                    private static function deep(n: int): int
                    {
                        if (n == 0) { throw new Broken("deep down", 42); }
                        try { return deep(n - 1) + 1; }
                        finally { log = log + "f" + n; }
                    }

                    private static function mix(h: long, text: string): long
                    {
                        let r = h * 31 + (long)text.length;
                        for (let i = 0; i < text.length; i++) { r = r * 131 + (long)text[i]; }
                        return r;
                    }

                    public static function run(n: int): long
                    {
                        log = "";
                        let h: long = 0;
                        const small = new int[3];
                        const nothing: Node = null;
                        const thing: Animal = new Dog();

                        try { h += (long)(10 / (n - 2)); } catch (DivideByZeroException e) { h = mix(h, "div:" + e.message()); }
                        try { h += (long)small[n]; } catch (OutOfRangeException e) { h = mix(h, "idx:" + e.message()); }
                        try { h += (long)nothing.value; } catch (NullReferenceException e) { h = mix(h, "null:" + e.message()); }
                        try { h += (long)"abc"[n]; } catch (Exception e) { h = mix(h, "str:" + e.message()); }
                        try { const bad: Cat = (Cat)thing; h += 1; } catch (InvalidCastException e) { h = mix(h, "cast:" + e.message()); }

                        try
                        {
                            try { h += (long)deep((n < 0 ? -n : n) % 5); }
                            catch (Broken b) { h = mix(h, "broken:" + b.message() + ":" + b.code); throw b; }
                            finally { log = log + "|inner"; }
                        }
                        catch (Exception e) { h = mix(h, "outer:" + e.message()); }
                        finally { log = log + "|outer"; }

                        if (n == 7) { throw new Broken("uncaught " + n, 7); }
                        if (n == 8) { const z = n - 8; return 1 / z; }
                        return mix(h, log);
                    }
                }
            }
            """));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())));
        var module = new BytecodeModule("E");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        using var forgeModule = new ForgeModule(module);
        forgeModule.InitializeStatics(compilation);
        BytecodeFunction function = module.Functions.First(f => f.Name == "E.P.run");
        ForgeFunction forge = forgeModule.Compile(function, out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"not lowered: {reason}");

        foreach (long n in new long[] { 0, 1, 2, 3, 4, 5, 6, 7, 8, -1, 9 })
        {
            long slow = interpreter.Execute(function, Value.Int(n)).Bits;
            bool ran = forge.TryRun([n], out long quick);
            Assert.True(
                (interpreter.Failure is null) == ran,
                $"n={n}: expected {(interpreter.Failure is null ? "a return" : interpreter.Failure.Value.Message)}, forge {(ran ? "returned" : forge.Failure?.Type + ": " + forge.Failure?.Message)}");
            if (ran)
            {
                Assert.Equal(slow, quick);
            }
            else
            {
                Assert.Equal(interpreter.Failure!.Value.Type, forge.Failure!.Value.Type);
                Assert.Equal(interpreter.Failure!.Value.Message, forge.Failure!.Value.Message);
            }
        }
    }

    [Fact]
    public void JsonRunsOnForge()
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("o.asl", """
            module O
            {
                public static class P
                {
                    public static function length(n: int): int { const j = { a: n, b: [n, n + 1] }; return Object.keys(j).length * 100 + j.b[1]; }
                }
            }
            """));
        compilation.Declare();
        compilation.BindBodies();
        var module = new BytecodeModule("O");
        new BytecodeGenerator(compilation, module).GenerateAll();

        using ForgeFunction forge = ForgeCompiler.Compile(module.Functions.First(f => f.Name == "O.P.length"), out string? reason)
            ?? throw new Xunit.Sdk.XunitException($"not lowered: {reason}");
        Assert.True(forge.TryRun([7], out long result), forge.Failure?.Message);
        Assert.Equal(208, result);
    }

    private static (Expected Interpreter, BytecodeModule Module) LoadModule()
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("f.asl", Source));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Select(d => d.Format())));

        var module = new BytecodeModule("F");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        return (interpreter, module);
    }

    private static (Expected Interpreter, BytecodeFunction Function) Load(string name)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("f.asl", Source));
        compilation.Declare();
        compilation.BindBodies();
        Assert.False(compilation.Diagnostics.HasErrors, string.Join("\n", compilation.Diagnostics.Items.Select(d => d.Format())));

        var module = new BytecodeModule("F");
        new BytecodeGenerator(compilation, module).GenerateAll();
        var interpreter = new Expected(module, compilation);
        interpreter.InitializeStatics();
        return (interpreter, module.Functions.First(f => f.Name == name));
    }
}
