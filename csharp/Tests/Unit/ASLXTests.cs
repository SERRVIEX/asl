namespace ASL.Tests.Unit;

using System.Diagnostics;
using ASL.Image;
using ASL.Runtime;

/// <summary>The compiled file (<c>.aslx</c>, <c>Docs/ASLX.md</c>): the format, the verifier, the linker against a host, and
/// damaged files, which must be refused cleanly (an <see cref="ASLXException"/>, never a crash or a hang).</summary>
public class ASLXTests
{
    private const string Rich = """
        module Game;
        import { List, Map } from System.Collections;
        import { Exception } from System;

        enum Mood { Calm, Angry }

        interface Shape { function area(): int; }

        class Box implements Shape
        {
            w: int;
            h: int;
            public Box(w: int, h: int) { self.w = w; self.h = h; }
            public function area(): int { return self.w * self.h; }
        }

        class Pair<T>
        {
            a: T;
            b: T;
            public Pair(a: T, b: T) { self.a = a; self.b = b; }
            public function first(): T { return self.a; }
        }

        public function total(shapes: List<Shape>): int
        {
            let sum = 0;
            foreach (const s in shapes) { sum += s.area(); }
            return sum;
        }

        public function safe(n: int): string
        {
            try
            {
                if (n < 0) { throw new Exception("negative"); }
                return $"ok {n}";
            }
            catch (Exception e)
            {
                return e.message();
            }
        }

        public function pick(m: Mood): string
        {
            switch (m)
            {
                case Mood.Calm: return "calm";
                default: return "angry";
            }
        }

        const shapes = new List<Shape>();
        shapes.add(new Box(2, 3));
        shapes.add(new Box(1, 4));
        const p = new Pair<string>("x", "y");
        const words = new Map<string, int>();
        words.set("a", 1);
        const add = (x: int) => x + total(shapes);
        return $"{total(shapes)} {p.first()} {safe(-1)} {safe(2)} {add(1)} {pick(Mood.Angry)} {words.count()}";
        """;

    private const string RichAnswer = "10 x negative ok 2 11 angry 1";

    private const string PlayersAPI = """
        module Game
        {
            public class Players
            {
                public extern static function setGlow(player: int, color: int): void;
                public extern static function health(player: int): int;
            }
        }
        """;

    private static ASLOptions RichOptions(bool strip = false) => new() { FileName = "rich.asl", Strip = strip };

    private static byte[] Compiled(string source = Rich, ASLOptions? options = null)
        => ASLX.Compile(source, options ?? RichOptions()).Bytes;

    // A file changed through its tables, then written again (a fresh content hash): what only the verifier can refuse
    private static byte[] Edited(byte[] bytes, Action<ASLXFile> edit)
    {
        ASLXFile file = ASLXCodec.Read(bytes);
        edit(file);
        return ASLXCodec.Write(file);
    }

    private static byte[] Rehashed(byte[] bytes)
    {
        ASLXCodec.ContentHash(bytes, bytes.AsSpan(48, 32));
        return bytes;
    }

    // Refused cleanly: an ASLXException, nothing else, and soon
    private static void Refused(byte[] bytes, ASLXHost? host = null)
    {
        Exception? thrown = Loaded(bytes, host);
        Assert.True(thrown is ASLXException, $"expected the file refused, got {thrown?.GetType().Name ?? "a load"}: {thrown?.Message}");
    }

    // Loaded or refused cleanly; the exception when it was refused, null when it loaded
    private static Exception? Loaded(byte[] bytes, ASLXHost? host = null)
    {
        var task = Task.Run(() =>
        {
            try
            {
                using ASLScript script = ASLScript.Load(bytes, new ASLOptions { Host = host, TimeLimit = TimeSpan.FromSeconds(1), MemoryLimit = 64L << 20 });
                return (Exception?)null;
            }
            catch (Exception e)
            {
                return e;
            }
        });
        Assert.True(task.Wait(TimeSpan.FromSeconds(20)), "loading the file hung");
        return task.Result;
    }

    [Fact]
    public void ACompiledFileRunsAsTheSourceDoes()
    {
        using ASLScript script = ASLScript.Load(Compiled());
        Assert.Equal(RichAnswer, script.Run()?.ToString());
    }

    [Fact]
    public void TheHeaderSaysWhatTheFileIs()
    {
        byte[] bytes = Compiled();
        Assert.Equal("ASLX"u8.ToArray(), bytes[..4]);
        Assert.Equal(ASLXFormat.Version, BitConverter.ToUInt16(bytes, 8));
        ASLXFile file = ASLXCodec.Read(bytes);
        Assert.Equal("asl 1", file.CompilerVersion);
        Assert.Equal("rich", file.ModuleName);
        Assert.Equal(["rich.asl"], file.Files);
        Assert.NotEqual(0, file.Flags & ASLXFormat.FlagDebug);
        byte[] expected = ASLX.SourceHash("rich", [new SourceFile("rich.asl", Rich)], [], strip: false);
        Assert.Equal(expected, ASLX.SourceHashOf(bytes));
    }

    [Fact]
    public void ReadingAndWritingAgainGivesTheSameBytes()
    {
        byte[] bytes = Compiled();
        Assert.Equal(bytes, ASLXCodec.Write(ASLXCodec.Read(bytes)));
        byte[] stripped = Compiled(options: RichOptions(strip: true));
        Assert.Equal(stripped, ASLXCodec.Write(ASLXCodec.Read(stripped)));
    }

    public static IEnumerable<object[]> CorpusFiles()
        => Directory.GetFiles(Path.Combine(AppContext.BaseDirectory, "corpus"), "*.asl")
            .Select(f => new object[] { Path.GetFileName(f) });

    // What the compiler makes, the verifier passes: every corpus program compiled to a file is checked as a file from
    // elsewhere is
    [Theory]
    [MemberData(nameof(CorpusFiles))]
    public void EveryCorpusProgramCompilesToAFileTheVerifierPasses(string name)
    {
        string source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "corpus", name));
        byte[] bytes = ASLX.Compile(source, new ASLOptions { FileName = name }).Bytes;
        Assert.Empty(ASLX.Check(bytes));
    }

    [Fact]
    public void TheSameSourceCompilesToTheSameBytes()
    {
        byte[] first = Compiled();

        // Whatever else the process compiled and ran between, generics of the same names among it
        using (ASLScript other = ASLScript.Forge("""
            import { List } from System.Collections;
            class Box { v: int; public Box(v: int) { self.v = v; } }
            const l = new List<Box>(); l.add(new Box(3));
            return l.count();
            """, new ASLOptions { FileName = "other.asl" }))
        {
            Assert.Equal(1, other.Run());
        }

        byte[] second = Compiled();
        Assert.Equal(first, second);
    }

    [Fact]
    public void StrippingDropsTheDebugInformationAndStillRuns()
    {
        byte[] full = Compiled();
        byte[] stripped = Compiled(options: RichOptions(strip: true));
        Assert.True(stripped.Length < full.Length);
        ASLXFile file = ASLXCodec.Read(stripped);
        Assert.Null(file.Debug);
        Assert.Equal(0, file.Flags & ASLXFormat.FlagDebug);
        Assert.NotEqual(0, file.Flags & ASLXFormat.FlagStripped);
        using ASLScript script = ASLScript.Load(stripped);
        Assert.Equal(RichAnswer, script.Run()?.ToString());
    }

    [Fact]
    public void TheCacheGivesBackTheFileForTheSameSourceSet()
    {
        string folder = Path.Combine(Path.GetTempPath(), "aslx-cache-test-" + Guid.NewGuid().ToString("N"));
        try
        {
            var cache = new ASLXCache(folder);
            var options = new ASLOptions { FileName = "rich.asl", Cache = cache };
            using (ASLScript first = ASLScript.Forge(Rich, options))
            {
                Assert.Equal(RichAnswer, first.Run()?.ToString());
            }

            Assert.Single(Directory.GetFiles(folder, "*.aslx"));
            using (ASLScript second = ASLScript.Forge(Rich, options))
            {
                Assert.Equal(RichAnswer, second.Run()?.ToString());
            }

            Assert.Single(Directory.GetFiles(folder, "*.aslx"));

            // A damaged entry is compiled again, not loaded
            string entry = Directory.GetFiles(folder, "*.aslx")[0];
            byte[] damaged = File.ReadAllBytes(entry);
            damaged[^1] ^= 0x55;
            File.WriteAllBytes(entry, damaged);
            using (ASLScript third = ASLScript.Forge(Rich, options))
            {
                Assert.Equal(RichAnswer, third.Run()?.ToString());
            }

            Assert.NotEqual(damaged, File.ReadAllBytes(entry));
        }
        finally
        {
            if (Directory.Exists(folder)) Directory.Delete(folder, true);
        }
    }

    [Fact]
    public void ANativeTheHostDoesNotProvideIsNamedWithItsSignature()
    {
        var compileHost = new ASLXHost { Sources = [new SourceFile("players.asl", PlayersAPI)] };
        byte[] bytes = ASLX.Compile("module Game; Players.setGlow(1, Players.health(1)); return 0;",
            new ASLOptions { FileName = "glow.asl", Host = compileHost }).Bytes;

        var host = new ASLXHost { Natives = [("Game.Players.health", "Game.Players.health(int): int")] };
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes, new ASLOptions { Host = host }));
        Assert.Contains("needs Game.Players.setGlow(int, int): void — not provided by this host", error.Problems);

        var wrongName = new ASLXHost
        {
            Natives = [("Game.Players.health", "Game.Players.health(int): int"), ("Game.Other.setGlow", "Game.Players.setGlow(int, int): void")],
        };
        Assert.Contains("needs Game.Players.setGlow(int, int): void — not provided by this host", ASLX.Check(bytes, wrongName));

        var other = new ASLXHost
        {
            Natives = [("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int): void")],
        };
        error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes, new ASLOptions { Host = other }));
        Assert.Contains("needs Game.Players.setGlow(int, int): void — this host provides Game.Players.setGlow(int): void", error.Problems);

        var full = new ASLXHost
        {
            Natives = [("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int, int): void")],
        };
        using ASLScript script = ASLScript.Load(bytes, new ASLOptions { Host = full });
        int glowed = -1;
        script.Bind("Game.Players.setGlow", (_, a) =>
        {
            glowed = (int)a[1].Bits;
            return Value.Null;
        });
        script.Bind("Game.Players.health", (_, a) => Value.Int(77));
        script.Run();
        Assert.Equal(77, glowed);
    }

    [Fact]
    public void AFileLinkedOnAWorkerLoadsWhereItRunsOnce()
    {
        var compileHost = new ASLXHost { Sources = [new SourceFile("players.asl", PlayersAPI)] };
        byte[] bytes = ASLX.Compile("module Game; Players.setGlow(1, Players.health(1)); return 0;",
            new ASLOptions { FileName = "glow.asl", Host = compileHost }).Bytes;
        var host = new ASLXHost
        {
            Natives = [("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int, int): void")],
        };

        // linked on a worker (read, verified, linked), loaded and run here
        ASLLinkedFile linked = Task.Run(() => ASLScript.Link(bytes, host)).Result;
        Assert.True(linked.Ready);
        using (ASLScript script = ASLScript.Load(linked, new ASLOptions { Host = host }))
        {
            int glowed = -1;
            script.Bind("Game.Players.setGlow", (_, a) =>
            {
                glowed = (int)a[1].Bits;
                return Value.Null;
            });
            script.Bind("Game.Players.health", (_, a) => Value.Int(77));
            script.Run();
            Assert.Equal(77, glowed);
        }

        // once: a second load, or a load after it was let go of, is refused
        Assert.False(linked.Ready);
        Assert.Throws<InvalidOperationException>(() => ASLScript.Load(linked, new ASLOptions { Host = host }));
        ASLLinkedFile unused = ASLScript.Link(Compiled());
        unused.Dispose();
        unused.Dispose();
        Assert.Throws<InvalidOperationException>(() => ASLScript.Load(unused));

        // what the host does not provide is refused by the link, on the worker
        var narrow = new ASLXHost { Natives = [("Game.Players.health", "Game.Players.health(int): int")] };
        var error = Assert.Throws<AggregateException>(() => Task.Run(() => ASLScript.Link(bytes, narrow)).Result);
        Assert.IsType<ASLXException>(error.InnerException);

        // a rich file the same way: what it runs is what the source runs
        using ASLScript rich = ASLScript.Load(Task.Run(() => ASLScript.Link(Compiled())).Result);
        Assert.Equal(RichAnswer, rich.Run()?.ToString());
    }

    [Fact]
    public void WhatTheHostRefusesIsNotLoaded()
    {
        byte[] bytes = Compiled();
        var host = new ASLXHost { Name = "the test host", Refused = [("System.Collections.Map", "no maps here")] };
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes, new ASLOptions { Host = host }));
        Assert.Contains(error.Problems, p => p.StartsWith("uses System.Collections.Map", StringComparison.Ordinal)
            && p.EndsWith("refused by the test host: no maps here", StringComparison.Ordinal));

        // Refused through Forge too: the source path loads the same file
        Assert.Throws<ASLXException>(() => ASLScript.Forge(Rich, new ASLOptions { FileName = "rich.asl", Host = host }));

        // What it does not refuse loads
        var allowing = new ASLXHost { Refused = [("System.IO", "no files")] };
        using ASLScript script = ASLScript.Load(bytes, new ASLOptions { Host = allowing });
        Assert.Equal(RichAnswer, script.Run()?.ToString());
    }

    [Fact]
    public void AnImportThisRuntimeDoesNotHaveIsNamed()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXImport list = file.Imports.First(i => i.Name == "List");
            list.Name = "Lisst";
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("System.Collections.Lisst", StringComparison.Ordinal) && p.Contains("not in this runtime's library", StringComparison.Ordinal));
    }

    [Fact]
    public void AnImportWhoseSignatureChangedIsNamed()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXImport add = file.Imports.First(i => i.Kind == ASLXImport.Method && i.Name == "add");
            add.Signature = add.Signature.Replace("(", "(int, ", StringComparison.Ordinal);
        });
        Refused(bytes);
    }

    [Fact]
    public void TheHostDescriptionRoundTripsThroughJSON()
    {
        var host = new ASLXHost
        {
            Name = "Game",
            Sources = [new SourceFile("players.asl", PlayersAPI)],
            Natives = [("Game.Players.health", "Game.Players.health(int): int")],
            Refused = [("System.IO", "no files")],
        };
        ASLXHost back = ASLXHost.FromJSON(host.ToJSON());
        Assert.Equal("Game", back.Name);
        Assert.Equal(PlayersAPI, back.Sources[0].Text);
        Assert.Equal(host.Natives, back.Natives);
        Assert.Equal("no files", back.Why("System.IO.File.read"));
        Assert.Null(back.Why("System.Collections.List"));
        Assert.Throws<FormatException>(() => ASLXHost.FromJSON("{\"format\":\"something else\"}"));
    }

    [Fact]
    public void AHostDescribedFromItsDeclarationsProvidesTheirExterns()
    {
        ASLXHost host = ASLXHost.Describe("Game", [new SourceFile("players.asl", PlayersAPI)], [("System.IO", "no files")]);
        Assert.Equal(
            [("Game.Players.health", "Game.Players.health(int): int"), ("Game.Players.setGlow", "Game.Players.setGlow(int, int): void")],
            host.Natives);

        // What a program compiled against it needs, it provides
        byte[] image = ASLX.Compile("module Game; Players.setGlow(1, Players.health(1)); return 0;",
            new ASLOptions { FileName = "glow.asl", Host = host }).Bytes;
        Assert.Empty(ASLX.Check(image, host));
        Assert.Equal("no files", host.Why("System.IO.File.read"));
    }

    // --- the verifier: files well formed as bytes, wrong as programs

    [Fact]
    public void AJumpOutsideTheFunctionIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXOperand[] operands = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => i.Operands.Any(o => o.Kind == ASLXOperand.Block)).Operands;
            int at = Array.FindIndex(operands, o => o.Kind == ASLXOperand.Block);
            operands[at].Index = 9999;
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("block 9999 does not exist", StringComparison.Ordinal));
    }

    [Fact]
    public void ARegisterPastTheFunctionsIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction ip = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => i.Operands.Any(o => o.Kind == ASLXOperand.Register));
            int at = Array.FindIndex(ip.Operands, o => o.Kind == ASLXOperand.Register);
            ip.Operands[at].Index = 100000;
        });
        Refused(bytes);
    }

    [Fact]
    public void ARegisterReadBeforeItIsWrittenIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            // The first instruction of a function reads what its last writes
            ASLXFunction function = file.Functions.First(f => f.Blocks.Length > 1 && f.Blocks[0].Any(i => i.Operands.Any(o => o.Kind == ASLXOperand.Register)));
            ASLXInstruction reader = function.Blocks[0].First(i => i.Operands.Any(o => o.Kind == ASLXOperand.Register));
            int at = Array.FindIndex(reader.Operands, o => o.Kind == ASLXOperand.Register);
            ASLXInstruction last = function.Blocks.SelectMany(b => b).Last(i => (i.Flags & ASLXInstruction.HasResult) != 0 && (i.Flags & ASLXInstruction.ResultIsSlot) == 0);
            reader.Operands[at].Index = last.Result;
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("before it is defined", StringComparison.Ordinal) || p.Contains("defined twice", StringComparison.Ordinal));
    }

    [Fact]
    public void ASymbolPastTheTablesIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction ip = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => i.Symbol >= 0);
            ip.Symbol = file.SymbolCount + 5;
        });
        Refused(bytes);
    }

    [Fact]
    public void ASlotOutsideTheFrameIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction ip = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => i.Operands.Any(o => o.Kind == ASLXOperand.Slot));
            int at = Array.FindIndex(ip.Operands, o => o.Kind == ASLXOperand.Slot);
            ip.Operands[at].Index = 1 << 20;
        });
        Refused(bytes);
    }

    [Fact]
    public void ANumberReadAsAReferenceIsRefused()
    {
        // The kind of file the fuzz found crashing the runtime: a field read from a number
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction load = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => (Bytecode.Op)i.Op == Bytecode.Op.FieldLoad && i.Operands.Length == 1);
            load.Operands[0] = new ASLXOperand { Kind = ASLXOperand.Integer, Constant = 0x7fff_0000 };
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("which it is never given", StringComparison.Ordinal) || p.Contains("before it is defined", StringComparison.Ordinal));
    }

    [Fact]
    public void AnArithmeticResultTypedAsAReferenceIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction add = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b).First(i => (Bytecode.Op)i.Op == Bytecode.Op.Add);
            add.Type = new ASLXBytecodeType { Kind = 7, Aggregate = -1 };
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("which it never does", StringComparison.Ordinal));
    }

    [Fact]
    public void ALogicalShiftAcceptsANumericParameterButRefusesAReferenceCount()
    {
        const string source = """
            function shifted(value: int, count: int, reference: string): int { return value >>> count; }
            """;
        byte[] good = ASLX.Compile(source).Bytes;
        using (ASLScript script = ASLScript.Load(good))
            Assert.Equal(int.MaxValue, script.Call<int>("shifted", -1, 1, "not a shift count"));

        byte[] bytes = Edited(good, file =>
        {
            ASLXFunction function = file.Functions.First(f => f.Name.EndsWith("shifted", StringComparison.Ordinal));
            ASLXInstruction shift = function.Blocks.SelectMany(b => b).Single(i => (Bytecode.Op)i.Op == Bytecode.Op.Ushr);
            shift.Operands[1] = new ASLXOperand { Kind = ASLXOperand.Parameter, Index = 2 };
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("reference parameter", StringComparison.Ordinal)
            && p.Contains("which it is never given", StringComparison.Ordinal));
    }

    [Fact]
    public void ANumberStoredIntoAReferenceLocalIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            foreach (ASLXFunction function in file.Functions)
            {
                ASLXInstruction[] code = [.. function.Blocks.SelectMany(b => b)];
                var locals = code.Where(i => (Bytecode.Op)i.Op == Bytecode.Op.Alloca && i.Type.Kind == 7).Select(i => i.Result).ToHashSet();
                ASLXInstruction? store = code.FirstOrDefault(i => (Bytecode.Op)i.Op == Bytecode.Op.Store && i.Operands[1].Kind == ASLXOperand.Register && locals.Contains(i.Operands[1].Index));
                if (store is null) continue;
                store.Operands[0] = new ASLXOperand { Kind = ASLXOperand.Integer, Constant = 0x7fff_0000 };
                return;
            }

            throw new InvalidOperationException("no reference local is stored to");
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("is kept", StringComparison.Ordinal) || p.Contains("never given", StringComparison.Ordinal));
    }

    [Fact]
    public void ReadingThroughAParameterNotTakenByAddressIsRefused()
    {
        const string source = """
            function bump(ref n: int, m: int): void { n = n + m; }
            let x = 1;
            bump(ref x, 2);
            return x;
            """;
        byte[] good = ASLX.Compile(source, new ASLOptions { FileName = "bump.asl" }).Bytes;
        Assert.Equal(3L, Convert.ToInt64(ASLScript.Load(good).Run()));

        // bump reads through m, a number it was given, instead of n
        byte[] bytes = Edited(good, file =>
        {
            ASLXFunction bump = file.Functions.First(f => f.Name.EndsWith("bump", StringComparison.Ordinal));
            foreach (ASLXInstruction ip in bump.Blocks.SelectMany(b => b))
            {
                for (int k = 0; k < ip.Operands.Length; k++)
                {
                    if (ip.Operands[k] is { Kind: ASLXOperand.Parameter, Index: 0 } && (Bytecode.Op)ip.Op is Bytecode.Op.Load or Bytecode.Op.Store) ip.Operands[k].Index = 1;
                }
            }
        });
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(bytes));
        Assert.Contains(error.Problems, p => p.Contains("does not take by address", StringComparison.Ordinal));
    }

    [Fact]
    public void ACallMustUseTheCalleesResultClass()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            var methods = file.Functions.Select(f => f.Symbol).ToHashSet();
            ASLXInstruction call = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b)
                .First(i => (Bytecode.Op)i.Op == Bytecode.Op.Call && methods.Contains(i.Symbol)
                    && (i.Flags & ASLXInstruction.HasResult) != 0);
            call.Type = new ASLXBytecodeType { Kind = call.Type.Kind == 7 ? (byte)3 : (byte)7, Aggregate = -1 };
        });
        Assert.Contains(ASLX.Check(bytes), p => p.Contains("wrong result class", StringComparison.Ordinal));
    }

    [Fact]
    public void AMethodCannotHaveTwoBodies()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXFunction[] methods = file.Functions.Where(f => f.Symbol >= 0).Take(2).ToArray();
            methods[1].Symbol = methods[0].Symbol;
        });
        Assert.Contains(ASLX.Check(bytes), p => p.Contains("more than one body", StringComparison.Ordinal));
    }

    [Fact]
    public void RegisterTrackingHasABoundedWorkingSet()
    {
        // At 65,536 registers a block needs 8 KiB. The next block would exceed 64 MiB.
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXFunction function = file.Functions[0];
            function.RegisterCount = ASLXFormat.MostRegisters;
            ASLXInstruction[] block = [new() { Op = (byte)Bytecode.Op.Ret }];
            function.Blocks = Enumerable.Repeat(block, 8193).ToArray();
        });
        Assert.Contains(ASLX.Check(bytes), p => p.Contains("verification budget", StringComparison.Ordinal));
    }

    [Fact]
    public void SlotReservationsAreBoundedBeforeAddition()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction allocation = file.Functions.SelectMany(f => f.Blocks[0])
                .First(i => (Bytecode.Op)i.Op == Bytecode.Op.Alloca);
            allocation.Flags |= ASLXInstruction.HasExtras;
            allocation.Extras |= ASLXInstruction.ExtraInteger;
            allocation.Integer = long.MaxValue;
            file.Functions[0].Blocks[0] = [allocation, allocation, new() { Op = (byte)Bytecode.Op.Ret }];
        });
        Assert.Contains(ASLX.Check(bytes), p => p.Contains("too many slots", StringComparison.Ordinal));
    }

    [Fact]
    public void ACallWithTheWrongNumberOfValuesIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXInstruction call = file.Functions.SelectMany(f => f.Blocks).SelectMany(b => b)
                .First(i => (Bytecode.Op)i.Op == Bytecode.Op.Call && i.Operands.Length > 1);
            call.Operands = call.Operands[..^1];
        });
        Refused(bytes);
    }

    [Fact]
    public void ABlockWithoutAnEndIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            ASLXFunction function = file.Functions.First(f => f.Blocks[0].Length > 1);
            function.Blocks[0] = function.Blocks[0][..^1];
        });
        Refused(bytes);
    }

    [Fact]
    public void AnUnknownOpcodeIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file => file.Functions[0].Blocks[0][0].Op = 250);
        Refused(bytes);
    }

    [Fact]
    public void ATypeThatContainsItselfIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file =>
        {
            int first = file.Definitions.FindIndex(d => d.Kind == ASLXDefinition.TypeKind && d.Container >= 0);
            ASLXDefinition type = file.Definitions[first];
            type.Container = file.Imports.Count + first;
        });
        Refused(bytes);
    }

    [Fact]
    public void ABudgetThatDoesNotMatchIsRefused()
    {
        byte[] bytes = Edited(Compiled(), file => file.Budget.Instructions += 1);
        Refused(bytes);
    }

    // --- damaged bytes

    [Fact]
    public void EveryFlippedByteIsRefused()
    {
        byte[] bytes = Compiled();
        var random = new Random(1234);
        for (int n = 0; n < 300; n++)
        {
            byte[] damaged = (byte[])bytes.Clone();
            int at = n < 80 ? n : random.Next(damaged.Length);
            damaged[at] ^= (byte)(1 << random.Next(8));
            Refused(damaged);
        }
    }

    [Theory]
    [InlineData(4321, true)]
    [InlineData(77, false)]
    [InlineData(2024, false)]
    public void ChecksMutatedBytecodeWithoutExecution(int seed, bool strip)
    {
        byte[] bytes = Compiled(options: RichOptions(strip));
        // Use the Rust suite's xorshift sequence to exercise the same offsets and bits.
        ulong state = unchecked((ulong)seed * 0x9E37_79B9_7F4A_7C15UL) | 1;
        int Next(int below)
        {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            return (int)(state % (ulong)below);
        }

        var clock = Stopwatch.StartNew();
        int refused = 0;
        int rounds = int.TryParse(Environment.GetEnvironmentVariable("ASLX_FUZZ_ROUNDS"), out int asked) ? asked : 1500;
        for (int n = 0; n < rounds; n++)
        {
            byte[] damaged = (byte[])bytes.Clone();
            int flips = 1 + Next(3);
            for (int f = 0; f < flips; f++)
            {
                int at = 80 + Next(damaged.Length - 80);
                damaged[at] = Next(4) == 0 ? (byte)Next(256) : (byte)(damaged[at] ^ (1 << Next(8)));
            }

            // A changed constant may still be valid. Check through linking without running initializers.
            if (ASLX.Check(Rehashed(damaged)).Count != 0) refused++;
        }

        Assert.True(refused > rounds * 2 / 3, $"only {refused} of {rounds} damaged files were refused");
        Assert.True(clock.Elapsed < TimeSpan.FromSeconds(Math.Max(1, rounds / 5)), $"{rounds} damaged files took {clock.Elapsed}");
    }

    [Fact]
    public void EveryTruncationIsRefused()
    {
        byte[] bytes = Compiled(options: RichOptions(strip: true));
        for (int length = 0; length < bytes.Length; length += length < 200 ? 1 : 7)
        {
            Refused(bytes[..length]);
            if (length >= 80) Refused(Rehashed(bytes[..length]));
        }
    }

    [Fact]
    public void OversizedCountsAreRefusedWithoutAllocating()
    {
        byte[] bytes = Compiled(options: RichOptions(strip: true));
        ASLXFile file = ASLXCodec.Read(bytes);

        // Each section's first number (a count in every section) made huge, the file rehashed
        for (int section = 0; section < 9; section++)
        {
            int directory = 80 + (section * 12);
            int offset = BitConverter.ToInt32(bytes, directory + 4);
            foreach (byte[] huge in new[] { new byte[] { 0xff, 0xff, 0xff, 0xff, 0x07 }, new byte[] { 0xff, 0xff, 0xff, 0x7f } })
            {
                byte[] damaged = (byte[])bytes.Clone();
                huge.CopyTo(damaged, offset);
                Refused(Rehashed(damaged));
            }
        }

        Assert.NotEmpty(file.Functions);
    }

    [Fact]
    public void AFileThatIsNotOneIsRefused()
    {
        Refused([]);
        Refused("ASLX"u8.ToArray());
        Refused(new byte[4096]);
        byte[] bytes = Compiled();
        byte[] future = (byte[])bytes.Clone();
        future[8] = 99;
        var error = Assert.Throws<ASLXException>(() => ASLScript.Load(Rehashed(future)));
        Assert.Contains("format version 99", error.Message);
    }
}
