#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;

namespace ASL.Image;

using ASL.Bytecode;

/// <summary>
/// Checks a file's tables before any symbol is made from them: every index in range, every reference of the right kind,
/// no cycle a walk could loop on, every function's code well formed (blocks, terminators, targets, opcodes and their
/// operand shapes, registers defined once and before they are read, slots inside what the function reserves). A file
/// that fails is never linked. Linear in the file's size.
/// </summary>
internal static class ASLXVerifier
{
    /// <summary>What a symbol number names.</summary>
    internal enum Kind : byte
    {
        None,
        Module,
        Type,
        TypeParameter,
        Field,
        EnumMember,
        Parameter,
        Method,
    }

    private static readonly int IntrinsicCount = Enum.GetValues<Semantics.Intrinsic>().Length;
    private static readonly int TokenKindCount = Enum.GetValues<Lexing.TokenKind>().Length;

    // Valid files do not need diagnostic strings for every definition and instruction. Keep
    // their locations as values and format them only inside a failing check's interpolation.
    private readonly record struct DefinitionLocation(int Index, string Name)
    {
        public override string ToString() => $"definition {Index} ({Name})";
    }

    private readonly record struct InstructionLocation(string Name, int Block, int Instruction)
    {
        public override string ToString() => $"{Name}: block {Block}, instruction {Instruction}";
    }

    /// <summary>The problems with a file, none when it is sound.</summary>
    public static List<string> Verify(ASLXFile file)
    {
        var problems = new List<string>();
        try
        {
            Check(file, problems);
        }
        catch (ASLXException e)
        {
            // the exception carries a copy of the problems found so far, or one of its own: each once
            foreach (string problem in e.Problems)
            {
                if (!problems.Contains(problem)) problems.Add(problem);
            }
        }

        return problems;
    }

    /// <summary>The kind of every symbol number: the imports' from their records, the definitions' from theirs.</summary>
    internal static Kind[] KindsOf(ASLXFile file)
    {
        var kinds = new Kind[file.SymbolCount];
        for (int i = 0; i < file.Imports.Count; i++)
        {
            kinds[i] = file.Imports[i].Kind switch
            {
                ASLXImport.Module => Kind.Module,
                ASLXImport.Type or ASLXImport.NestedType => Kind.Type,
                ASLXImport.Field => Kind.Field,
                ASLXImport.Method => Kind.Method,
                ASLXImport.EnumMember => Kind.EnumMember,
                ASLXImport.Parameter => Kind.Parameter,
                ASLXImport.TypeParameter => Kind.TypeParameter,
                _ => Kind.None,
            };
        }

        for (int i = 0; i < file.Definitions.Count; i++)
        {
            kinds[file.Imports.Count + i] = file.Definitions[i].Kind switch
            {
                ASLXDefinition.ModuleKind => Kind.Module,
                ASLXDefinition.TypeKind => Kind.Type,
                ASLXDefinition.TypeParameterKind => Kind.TypeParameter,
                ASLXDefinition.FieldKind => Kind.Field,
                ASLXDefinition.EnumMemberKind => Kind.EnumMember,
                ASLXDefinition.ParameterKind => Kind.Parameter,
                ASLXDefinition.MethodKind => Kind.Method,
                _ => Kind.None,
            };
        }

        return kinds;
    }

    /// <summary>What a file's code and tables need, counted the way the BUDGET section records it.</summary>
    public static ASLXBudget BudgetOf(ASLXFile file)
    {
        var budget = new ASLXBudget { Functions = file.Functions.Count };
        var statics = new HashSet<int>();
        foreach (ASLXFunction function in file.Functions)
        {
            budget.MostRegisters = Math.Max(budget.MostRegisters, function.RegisterCount);
            budget.MostSlots = Math.Max(budget.MostSlots, SlotLimit(function));
            foreach (ASLXInstruction[] block in function.Blocks)
            {
                budget.Instructions += block.Length;
                foreach (ASLXInstruction ip in block)
                {
                    if (ip.Op is (byte)Op.StaticAddr or (byte)Op.StaticLoad or (byte)Op.StaticStore && ip.Symbol >= 0) statics.Add(ip.Symbol);
                }
            }
        }

        budget.StaticWords = statics.Count;
        foreach (string text in file.Strings) budget.StringBytes += Encoding.UTF8.GetByteCount(text);
        return budget;
    }

    /// <summary>The slots a function reserves: every allocation its entry block opens with (as Forge counts them).</summary>
    internal static long SlotLimit(ASLXFunction function)
    {
        long limit = 0;
        if (function.Blocks.Length == 0) return 0;
        foreach (ASLXInstruction ip in function.Blocks[0])
        {
            if (ip.Op != (byte)Op.Alloca) break;
            long words = Math.Max(ip.Integer, 1);
            if (words > ASLXFormat.MostRegisters - limit) return ASLXFormat.MostRegisters + 1L;
            limit += words;
        }

        return limit;
    }

    private static void Check(ASLXFile file, List<string> problems)
    {
        void Fail(string what)
        {
            problems.Add(what);
            if (problems.Count >= 20) throw new ASLXException(problems.ToList());
        }

        if (file.CompilerVersion != ASLXFormat.CompilerVersion)
        {
            Fail($"compiled by '{file.CompilerVersion}': this runtime loads '{ASLXFormat.CompilerVersion}'");
            return;
        }

        int symbols = file.SymbolCount;
        int types = file.Types.Count;
        Kind[] kinds = KindsOf(file);
        bool Sym(int index) => index >= 0 && index < symbols;
        bool Is(int index, Kind kind) => Sym(index) && kinds[index] == kind;
        bool OptionalType(int index) => index >= -1 && index < types;
        bool Type(int index) => index >= 0 && index < types;
        bool Types(int[] indices) => indices.All(Type);

        // TYPEREFS: each built from earlier types and from symbols of the right kind
        for (int i = 0; i < types; i++)
        {
            ASLXTypeRef type = file.Types[i];
            bool Earlier(int index) => index >= 0 && index < i;
            bool ok = type.Tag switch
            {
                <= ASLXTypeRef.Object => true,
                ASLXTypeRef.Aggregate => Is(type.Symbol, Kind.Type) && type.Types.All(Earlier),
                ASLXTypeRef.Parameter => Is(type.Symbol, Kind.TypeParameter),
                ASLXTypeRef.Array => Earlier(type.Element) && type.Rank is >= 1 and <= 32,
                ASLXTypeRef.Tuple => type.Types.All(Earlier),
                ASLXTypeRef.Union => type.Types.Length >= 1 && type.Types.All(Earlier),
                ASLXTypeRef.Nullable => Earlier(type.Element),
                ASLXTypeRef.Record => Earlier(type.Element) && Earlier(type.Second),
                ASLXTypeRef.Literal => Earlier(type.Element),
                _ => false,
            };
            if (!ok) Fail($"type {i} (tag {type.Tag}) names what it may not");
        }

        // IMPORTS: parents earlier, of the kind the import needs
        for (int i = 0; i < file.Imports.Count; i++)
        {
            ASLXImport import = file.Imports[i];
            bool Parent(params Kind[] allowed) => import.Parent >= 0 && import.Parent < i && allowed.Contains(kinds[import.Parent]);
            bool ok = import.Kind switch
            {
                ASLXImport.Module or ASLXImport.Type => true,
                ASLXImport.NestedType or ASLXImport.Field or ASLXImport.EnumMember => Parent(Kind.Type),
                ASLXImport.Method => Parent(Kind.Type) && import.SymbolKind is >= 4 and <= 8 && import.Flags <= 3,
                ASLXImport.Parameter => Parent(Kind.Method),
                ASLXImport.TypeParameter => Parent(Kind.Type, Kind.Method),
                _ => false,
            };
            if (!ok) Fail($"import {i} ({import.Name}) has a parent or kind it may not have");
        }

        foreach (ASLXNative native in file.Natives)
        {
            if (!Is(native.Symbol, Kind.Method)) Fail($"the native {native.Name} names no method");
        }

        // TYPES: references in range and of their kinds
        const int KnownModifiers = 0x1FFF;
        for (int j = 0; j < file.Definitions.Count; j++)
        {
            ASLXDefinition d = file.Definitions[j];
            int self = file.Imports.Count + j;
            var name = new DefinitionLocation(self, d.Name);
            if (d.Container < -1 || d.Container >= symbols || d.Container == self) Fail($"{name} has a container out of range");
            if ((d.Modifiers & ~KnownModifiers) != 0) Fail($"{name} has unknown modifiers");
            if (d.File > file.FileCount) Fail($"{name} names a file there is not");
            switch (d.Kind)
            {
                case ASLXDefinition.ModuleKind:
                    if (d.Container != -1) Fail($"{name}: a module is in nothing");
                    break;
                case ASLXDefinition.TypeKind:
                    if (d.AggregateKind > 4) Fail($"{name} has aggregate kind {d.AggregateKind}");
                    if (d.TypeFlags > 3) Fail($"{name} has unknown flags");
                    if (Sym(d.Container) && kinds[d.Container] is not (Kind.Module or Kind.Type)) Fail($"{name} is inside what holds no types");
                    if (d.InstantiatedFrom != -1 && !Is(d.InstantiatedFrom, Kind.Type)) Fail($"{name} is instantiated from what is no type");
                    if (!Types(d.TypeArguments) || !Types(d.Interfaces) || !OptionalType(d.ConstructedSelf) || !OptionalType(d.BaseType) || !OptionalType(d.BackingType))
                    {
                        Fail($"{name} names a type there is not");
                    }

                    if (!d.TypeParameters.All(p => Is(p, Kind.TypeParameter))) Fail($"{name} has a type parameter that is not one");
                    if (!d.Members.All(m => Sym(m) && kinds[m] is Kind.Field or Kind.Method or Kind.Type or Kind.EnumMember)) Fail($"{name} has a member that cannot be one");
                    break;
                case ASLXDefinition.TypeParameterKind:
                    if (!OptionalType(d.BaseConstraint) || !Types(d.InterfaceConstraints)) Fail($"{name} names a type there is not");
                    break;
                case ASLXDefinition.FieldKind:
                    if (!Type(d.Type)) Fail($"{name} has a type there is not");
                    if (d.FieldFlags > 3) Fail($"{name} has unknown flags");
                    if (Sym(d.Container) && kinds[d.Container] != Kind.Type) Fail($"{name} is a field of what is no type");
                    break;
                case ASLXDefinition.EnumMemberKind:
                    break;
                case ASLXDefinition.ParameterKind:
                    if (!Type(d.Type) || !OptionalType(d.GroupProps)) Fail($"{name} has a type there is not");
                    if (d.Mode > 3 || d.ParameterFlags > 7) Fail($"{name} has an unknown mode or flags");
                    if (d.DefaultKind is 1 or 2 && d.DefaultLiteral is < 1 or > 8) Fail($"{name} has an unknown default");
                    if (Sym(d.Container) && kinds[d.Container] != Kind.Method) Fail($"{name} is a parameter of what is no method");
                    break;
                case ASLXDefinition.MethodKind:
                    if (d.SymbolKind is < 4 or > 8) Fail($"{name} has symbol kind {d.SymbolKind}");
                    if (d.Intrinsic >= IntrinsicCount) Fail($"{name} has intrinsic {d.Intrinsic}, which does not exist");
                    if (d.Operator >= TokenKindCount) Fail($"{name} has operator {d.Operator}, which does not exist");
                    if (d.MethodFlags > 255) Fail($"{name} has unknown flags");
                    if (d.InstantiatedFrom != -1 && !Is(d.InstantiatedFrom, Kind.Method)) Fail($"{name} is instantiated from what is no method");
                    if (!Types(d.TypeArguments) || !Type(d.ReturnType)) Fail($"{name} names a type there is not");
                    if (!d.TypeParameters.All(p => Is(p, Kind.TypeParameter))) Fail($"{name} has a type parameter that is not one");
                    for (int p = 0; p < d.Parameters.Length; p++)
                    {
                        int parameter = d.Parameters[p];
                        if (!Is(parameter, Kind.Parameter))
                        {
                            Fail($"{name} has a parameter that is not one");
                            break;
                        }

                        if (parameter >= file.Imports.Count && file.Definitions[parameter - file.Imports.Count].Ordinal != p)
                        {
                            Fail($"{name}'s parameter {p} says it is at {file.Definitions[parameter - file.Imports.Count].Ordinal}");
                        }
                    }

                    if (Sym(d.Container) && kinds[d.Container] != Kind.Type) Fail($"{name} is a method of what is no type");
                    break;
            }
        }

        if (problems.Count > 0) throw new ASLXException(problems.ToList());

        // No walk can loop: containers, bases and generics each end
        Acyclic(file, "container", j => file.Definitions[j].Container);
        Acyclic(file, "base type", j => file.Definitions[j] is { Kind: ASLXDefinition.TypeKind, BaseType: >= 0 } d
            && file.Types[d.BaseType] is { Tag: ASLXTypeRef.Aggregate } baseRef ? baseRef.Symbol : -1);
        Acyclic(file, "generic", j => file.Definitions[j].InstantiatedFrom);

        // CODE
        for (int f = 0; f < file.Functions.Count; f++)
        {
            CheckFunction(file, file.Functions[f], kinds, Fail);
        }

        if (problems.Count > 0) throw new ASLXException(problems.ToList());
        CheckCalls(file, Fail);
        foreach (ASLXFunction function in file.Functions) CheckClasses(function, Fail);

        // EXPORTS and DYNAMIC
        foreach (ASLXExport export in file.Exports)
        {
            if (export.Function < 0 || export.Function >= file.Functions.Count || export.Kind is < 1 or > 2) Fail($"the export {export.Name} names no function");
        }

        if (!file.StaticInitializers.All(s => Is(s, Kind.Method)) || !file.GenericStaticInitializers.All(s => Is(s, Kind.Method)))
        {
            Fail("a static initialiser is no method");
        }

        if (!file.ConstructedBases.All(s => Is(s, Kind.Type))) Fail("a constructed base is no type");
        if (!file.DynamicDelegates.All(s => Is(s, Kind.Method))) Fail("a dynamic delegate is no method");
        if (!file.DynamicParameters.All(e => Is(e.Method, Kind.Method) && e.Parameters.All(p => Is(p, Kind.Parameter)))) Fail("a dynamic parameter table names what it may not");
        if (!file.DynamicFunctions.All(e => Is(e.Method, Kind.Method) && e.Overloads.All(p => Is(p, Kind.Method)))) Fail("a dynamic function table names what it may not");
        if (!file.DynamicMethods.All(e => Is(e.Type, Kind.Type) && e.Overloads.All(p => Is(p, Kind.Method)))) Fail("a dynamic method table names what it may not");
        if (!file.DynamicArrayMethods.All(e => e.Overloads.All(p => Is(p, Kind.Method)))) Fail("a dynamic array method table names what it may not");
        if (!file.DynamicTypeMethods.All(e => e.Overloads.All(p => Is(p, Kind.Method)))) Fail("a dynamic type method table names what it may not");

        // DEBUG lines up with CODE
        if (file.Debug is { } debug)
        {
            if (debug.Count != file.Functions.Count) Fail("the DEBUG section does not describe every function");
            foreach (ASLXFunctionDebug function in debug)
            {
                if (function.File > file.FileCount) Fail("a line table names a file there is not");
            }
        }

        // BUDGET: what the code says
        ASLXBudget counted = BudgetOf(file);
        if (!counted.Equals(file.Budget))
        {
            Fail($"the budget says {Describe(file.Budget)}, the code {Describe(counted)}");
        }

        if (problems.Count > 0) throw new ASLXException(problems.ToList());
    }

    private static string Describe(ASLXBudget b)
        => $"{b.Functions} functions, {b.Instructions} instructions, {b.MostRegisters} registers, {b.MostSlots} slots, {b.StaticWords} statics, {b.StringBytes} string bytes";

    // A definition's chain through `next` (a symbol number, or -1) must end: imports end it, and so does -1
    private static void Acyclic(ASLXFile file, string what, Func<int, int> next)
    {
        int count = file.Definitions.Count;
        var state = new byte[count];
        var path = new List<int>();
        for (int start = 0; start < count; start++)
        {
            if (state[start] != 0) continue;
            path.Clear();
            int at = start;
            while (true)
            {
                if (state[at] == 2) break;
                if (state[at] == 1) throw new ASLXException($"definition {file.Imports.Count + at} ({file.Definitions[at].Name}) is its own {what}");
                state[at] = 1;
                path.Add(at);
                int to = next(at) - file.Imports.Count;
                if (to < 0 || to >= count) break;
                at = to;
            }

            foreach (int done in path) state[done] = 2;
        }
    }

    // What an instruction makes, as a call passes it: text made of a value is a reference, a comparison a whole number
    // (both typed by what they read)
    private static char CallClassOf(ASLXInstruction ip) => (Op)ip.Op switch
    {
        Op.StringOf => 'r',
        Op op when Ops.IsComparison(op) => 'i',
        _ => ClassOf(ip.Type.Kind),
    };

    // What a value is, as a call passes it: a whole number, a real one, a reference or a struct
    private static char ClassOf(byte kind) => kind switch
    {
        1 or 2 or 3 or 4 => 'i',
        5 or 6 => 'f',
        7 => 'r',
        8 => 's',
        _ => 'v',
    };

    // No number becomes a reference through a call: a parameter that holds a reference (or a struct, passed by one) is
    // given a reference, a struct, or a slot's word. A number parameter may be given anything (the compiler passes a
    // reference's word for some: a bool test, a handle), which reads it and makes nothing of it.
    private static bool CallClassFits(char wants, char passes, byte operandKind)
    {
        if (wants == passes || operandKind == ASLXOperand.Slot) return true;
        if (wants is 'r' or 's') return passes is 'r' or 's' && (wants == 's' || passes == 'r');
        return true;
    }

    // Each call to a function of the file passes as many values as it takes, each of the class its parameter is
    private static void CheckCalls(ASLXFile file, Action<string> fail)
    {
        var bodies = new Dictionary<int, ASLXFunction>();
        foreach (ASLXFunction function in file.Functions)
        {
            if (function.Symbol >= 0 && !bodies.TryAdd(function.Symbol, function))
            {
                fail($"{function.Name}: method {function.Symbol} has more than one body");
            }
        }

        foreach (ASLXFunction function in file.Functions)
        {
            var classes = new char[function.RegisterCount];
            foreach (ASLXInstruction[] block in function.Blocks)
            {
                foreach (ASLXInstruction ip in block)
                {
                    if ((ip.Flags & ASLXInstruction.HasResult) != 0 && (ip.Flags & ASLXInstruction.ResultIsSlot) == 0) classes[ip.Result] = CallClassOf(ip);
                }
            }

            for (int b = 0; b < function.Blocks.Length; b++)
            {
                foreach (ASLXInstruction ip in function.Blocks[b])
                {
                    if ((Op)ip.Op is not (Op.Call or Op.CallVirt or Op.CallIface) || !bodies.TryGetValue(ip.Symbol, out ASLXFunction? callee)) continue;
                    if ((ip.Flags & ASLXInstruction.HasResult) != 0 && ClassOf(ip.Type.Kind) != ClassOf(callee.ReturnType.Kind))
                    {
                        fail($"{function.Name}: block {b} uses the wrong result class for {callee.Name}");
                    }

                    ASLXOperand[] values = [.. ip.Operands.Where(o => o.Kind != ASLXOperand.Block)];
                    if (values.Length != callee.ParameterTypes.Length)
                    {
                        fail($"{function.Name}: block {b} calls {callee.Name} with {values.Length} values, it takes {callee.ParameterTypes.Length}");
                        continue;
                    }

                    for (int i = 0; i < values.Length; i++)
                    {
                        char wants = ClassOf(callee.ParameterTypes[i].Kind);
                        char passes = values[i].Kind switch
                        {
                            ASLXOperand.Register => classes[values[i].Index],
                            ASLXOperand.Parameter => ClassOf(function.ParameterTypes[values[i].Index].Kind),
                            ASLXOperand.Integer => 'i',
                            ASLXOperand.Real => 'f',
                            ASLXOperand.Slot => values[i].IsFloat ? 'f' : 'i',
                            _ => 'v',
                        };
                        if (!CallClassFits(wants, passes, values[i].Kind))
                        {
                            fail($"{function.Name}: block {b} passes {callee.Name} a value of class {passes} for parameter {i}, which takes {wants}");
                            break;
                        }
                    }
                }
            }
        }
    }

    // The class of value a bytecode type holds: a reference, a struct, nothing, or a number
    private static char KindClass(byte kind) => kind switch
    {
        7 => 'r',
        8 => 's',
        0 => 'v',
        _ => 'n',
    };

    // The class of what an instruction writes: an address (of a local, a field, an element, a static), a comparison's
    // bool, a string; otherwise what its type says
    internal static char ResultClass(ASLXInstruction ip) => (Op)ip.Op switch
    {
        Op.Alloca or Op.FieldAddr or Op.ArrayAddr or Op.StaticAddr => 'a',
        Op.StringOf => 'r',
        Op op when Ops.IsComparison(op) => 'n',
        _ => KindClass(ip.Type.Kind),
    };

    // Each frame slot's bytecode type: the local reserved there (the allocas that open the entry block, one slot each,
    // a struct's several), -1 for a slot no single-slot local starts
    private static int[] SlotKinds(ASLXFunction function, long slots)
    {
        var kinds = new int[Math.Max(0, Math.Min(slots, ASLXFormat.MostRegisters))];
        Array.Fill(kinds, -1);
        int next = 0;
        foreach (ASLXInstruction ip in function.Blocks[0])
        {
            if ((Op)ip.Op != Op.Alloca) break;
            long words = Math.Max(ip.Integer, 1);
            if (ip.Integer == 1 && next < kinds.Length) kinds[next] = ip.Type.Kind;
            next += (int)Math.Min(words, ASLXFormat.MostRegisters);
            if (next >= kinds.Length) break;
        }

        return kinds;
    }

    /// <summary>The class of value an operand holds (<c>Docs/ASLX.md</c>, "Value classes"): lower case for what an
    /// instruction wrote, upper case for a parameter, <c>k</c> a constant, <c>w</c> a slot no local holds.</summary>
    internal static char ValueClass(ASLXFunction function, ASLXInstruction?[] definers, int[] slotKinds, ASLXOperand operand) => operand.Kind switch
    {
        ASLXOperand.Register => definers[operand.Index] is { } d ? ResultClass(d) : 'u',
        ASLXOperand.Parameter => char.ToUpperInvariant(KindClass(function.ParameterTypes[operand.Index].Kind)),
        ASLXOperand.Slot => operand.Index < slotKinds.Length && slotKinds[operand.Index] >= 0 ? KindClass((byte)slotKinds[operand.Index]) : 'w',
        ASLXOperand.Integer or ASLXOperand.Real => 'k',
        ASLXOperand.Block => 'b',
        ASLXOperand.Symbol => 'y',
        _ => '-',
    };

    // Each operand holds a class of value its instruction takes there, and each write puts a value where one of its
    // class may go (a reference's word only where a reference is kept)
    private static void CheckClasses(ASLXFunction function, Action<string> fail)
    {
        var definers = new ASLXInstruction?[function.RegisterCount];
        foreach (ASLXInstruction[] block in function.Blocks)
        {
            foreach (ASLXInstruction ip in block)
            {
                if ((ip.Flags & ASLXInstruction.HasResult) != 0 && (ip.Flags & ASLXInstruction.ResultIsSlot) == 0) definers[ip.Result] = ip;
            }
        }

        int[] slotKinds = SlotKinds(function, SlotLimit(function));
        for (int b = 0; b < function.Blocks.Length; b++)
        {
            ASLXInstruction[] block = function.Blocks[b];
            for (int i = 0; i < block.Length; i++)
            {
                ASLXInstruction ip = block[i];
                var op = (Op)ip.Op;
                string where = $"{function.Name}: block {b}, instruction {i} ({Ops.NameOf(op)})";
                char Of(ASLXOperand operand) => ValueClass(function, definers, slotKinds, operand);
                for (int k = 0; k < ip.Operands.Length; k++)
                {
                    char given = Of(ip.Operands[k]);
                    if (ASLXShapes.Note($"@{Ops.NameOf(op)} {(int)op} {k} {given}")) continue;
                    if (!ASLXOrigins.Takes(op, k, given))
                    {
                        fail($"{where}: operand {k} is {ASLXOrigins.Describe(given)}, which it is never given");
                        return;
                    }
                }

                // What it makes is what this opcode makes (an addition is no reference, whatever its type says), and
                // what it reads out of a local is what the local holds
                if ((ip.Flags & ASLXInstruction.HasResult) != 0)
                {
                    char made = ResultClass(ip);
                    if (!ASLXShapes.Note($"^{Ops.NameOf(op)} {(int)op} {made}") && !ASLXOrigins.Makes(op, made))
                    {
                        fail($"{where}: makes {ASLXOrigins.Describe(made)}, which it never does");
                        return;
                    }
                }

                if (op == Op.Load && ip.Operands.Length == 1 && ip.Operands[0] is { Kind: ASLXOperand.Register } from
                    && definers[from.Index] is { } held && (Op)held.Op == Op.Alloca)
                {
                    char reads = KindClass(ip.Type.Kind), holds = KindClass(held.Type.Kind);
                    if (reads != holds && (reads is 'r' or 's' || holds is 'r' or 's'))
                    {
                        fail($"{where}: reads {ASLXOrigins.Describe(reads)} out of a local that holds {ASLXOrigins.Describe(holds)}");
                        return;
                    }
                }

                // Where it writes: its result slot, or what it stores into
                if ((ip.Flags & (ASLXInstruction.HasResult | ASLXInstruction.ResultIsSlot)) == (ASLXInstruction.HasResult | ASLXInstruction.ResultIsSlot))
                {
                    int kind = ip.Result < slotKinds.Length ? slotKinds[ip.Result] : -1;
                    if (!Fits(kind, ResultClass(ip), default))
                    {
                        fail($"{where}: writes {ASLXOrigins.Describe(ResultClass(ip))} into slot {ip.Result}, which holds {ASLXOrigins.Describe(kind < 0 ? 'w' : KindClass((byte)kind))}");
                        return;
                    }
                }

                (int Kind, ASLXOperand Value)? write = op switch
                {
                    Op.Store when ip.Operands.Length == 2 => (ip.Operands[1] is { Kind: ASLXOperand.Register } to && definers[to.Index] is { } local
                        && (Op)local.Op == Op.Alloca ? local.Type.Kind : ip.Type.Kind, ip.Operands[0]),
                    Op.FieldStore or Op.StaticStore or Op.ArrayStore when ip.Operands.Length > 0 => (ip.Type.Kind, ip.Operands[^1]),
                    Op.Ret when ip.Operands.Length == 1 => (function.ReturnType.Kind, ip.Operands[0]),
                    _ => null,
                };
                if (write is { } w && !Fits(w.Kind, Of(w.Value), w.Value))
                {
                    fail($"{where}: puts {ASLXOrigins.Describe(Of(w.Value))} where {ASLXOrigins.Describe(w.Kind < 0 ? 'w' : KindClass((byte)w.Kind))} is kept");
                    return;
                }
            }
        }
    }

    // Whether a value of a class may be kept where a bytecode type is (-1: a slot no local holds): a reference only from
    // a reference (or null: the constant 0, no operand, a word never written), a struct only from a struct; a number
    // from anything
    private static bool Fits(int kind, char given, ASLXOperand value)
    {
        char wants = kind < 0 ? 'w' : KindClass((byte)kind);
        if (ASLXShapes.Note($"={wants}{given}")) return true;
        return wants switch
        {
            'r' => given is 'r' or 'R' or 'u' or '-' || (given == 'k' && value.Kind == ASLXOperand.Integer && value.Constant == 0),
            's' => given is 's' or 'S' or 'u',
            'w' => given is not ('r' or 'R' or 's' or 'S' or 'a'),
            _ => true,
        };
    }

    private static void CheckFunction(ASLXFile file, ASLXFunction function, Kind[] kinds, Action<string> report)
    {
        // The flow is followed only through a function whose every index is in range
        bool broken = false;
        void fail(string problem)
        {
            broken = true;
            report(problem);
        }

        string name = function.Name;
        int symbols = kinds.Length;
        int blocks = function.Blocks.Length;
        int registers = function.RegisterCount;
        int parameters = function.ParameterTypes.Length;
        long slots = SlotLimit(function);
        if (function.Symbol != -1 && (function.Symbol < 0 || function.Symbol >= symbols || kinds[function.Symbol] != Kind.Method))
        {
            fail($"{name}: its symbol is no method");
        }

        bool BcOk(ASLXBytecodeType type) => type.Kind <= 8 && (type.Kind is 7 or 8
            ? type.Aggregate == -1 || (type.Aggregate >= 0 && type.Aggregate < symbols && kinds[type.Aggregate] == Kind.Type)
            : true) && (type.Kind != 8 || type.Aggregate >= 0);
        if (!BcOk(function.ReturnType) || !function.ParameterTypes.All(BcOk)) fail($"{name}: its signature names what it may not");
        if (blocks == 0)
        {
            fail($"{name} has no blocks");
            return;
        }

        if (slots > ASLXFormat.MostRegisters) fail($"{name} reserves too many slots");
        var definedBy = new int[registers];
        Array.Fill(definedBy, -1);

        // Per block: what it defines, and the edges out of it (its terminator's targets and its unwind blocks)
        var successors = new List<int>[blocks];
        var unwinds = new List<int>[blocks];
        for (int b = 0; b < blocks; b++)
        {
            ASLXInstruction[] block = function.Blocks[b];
            successors[b] = [];
            unwinds[b] = [];
            if (block.Length == 0)
            {
                fail($"{name}: block {b} is empty");
                continue;
            }

            for (int i = 0; i < block.Length; i++)
            {
                ASLXInstruction ip = block[i];
                var where = new InstructionLocation(name, b, i);
                if (ip.Op >= Ops.Count)
                {
                    fail($"{where}: opcode {ip.Op} does not exist");
                    continue;
                }

                bool terminator = Ops.IsTerminator((Op)ip.Op);
                if (terminator != (i == block.Length - 1)) fail(terminator ? $"{where}: a terminator before the end of its block" : $"{name}: block {b} does not end in a terminator");
                if (!BcOk(ip.Type) || ((ip.Extras & ASLXInstruction.ExtraSecondType) != 0 && !BcOk(ip.SecondType))) fail($"{where}: its type names what it may not");
                if (ip.DeclaredType >= file.Types.Count) fail($"{where}: its declared type does not exist");
                if (ip.Symbol >= symbols) fail($"{where}: its symbol does not exist");
                if ((ip.Flags & ASLXInstruction.HasUnwind) != 0)
                {
                    if (ip.Unwind < 0 || ip.Unwind >= blocks) fail($"{where}: its unwind block does not exist");
                    else unwinds[b].Add(ip.Unwind);
                }

                if ((ip.Flags & ASLXInstruction.ResultIsSlot) != 0 && (ip.Flags & ASLXInstruction.HasResult) == 0) fail($"{where}: a slot result with no result");
                if ((ip.Flags & ASLXInstruction.HasResult) != 0)
                {
                    if ((ip.Flags & ASLXInstruction.ResultIsSlot) != 0)
                    {
                        if (ip.Result >= slots || ip.ResultSlotWidth is not (0 or 1 or 2 or 4 or 8)) fail($"{where}: its result slot is outside the frame");
                    }
                    else if (ip.Result >= registers)
                    {
                        fail($"{where}: register {ip.Result} is past the function's {registers}");
                    }
                    else if (definedBy[ip.Result] != -1)
                    {
                        fail($"{where}: register {ip.Result} is defined twice");
                    }
                    else
                    {
                        definedBy[ip.Result] = b;
                    }
                }

                foreach (ASLXOperand operand in ip.Operands)
                {
                    switch (operand.Kind)
                    {
                        case ASLXOperand.Register when operand.Index >= registers:
                            fail($"{where}: register {operand.Index} is past the function's {registers}");
                            break;
                        case ASLXOperand.Parameter when operand.Index >= parameters:
                            fail($"{where}: parameter {operand.Index} is past the function's {parameters}");
                            break;
                        case ASLXOperand.Block when operand.Index >= blocks:
                            fail($"{where}: block {operand.Index} does not exist");
                            break;
                        case ASLXOperand.Block:
                            successors[b].Add(operand.Index);
                            break;
                        case ASLXOperand.Symbol when operand.Index >= symbols:
                            fail($"{where}: symbol {operand.Index} does not exist");
                            break;
                        case ASLXOperand.Slot when operand.Index >= slots || operand.Width is not (1 or 2 or 4 or 8):
                            fail($"{where}: slot {operand.Index}:{operand.Width} is outside the frame");
                            break;
                    }
                }

                foreach (int target in ip.CaseBlocks)
                {
                    if (target < 0 || target >= blocks) fail($"{where}: a case goes to a block there is not");
                    else successors[b].Add(target);
                }

                if (ASLXShapes.Check(ip, kinds) is { } shape) fail($"{where} ({Ops.NameOf((Op)ip.Op)}): {shape}");
            }
        }

        // The edges out of each block: its terminator's targets, then the unwind blocks only an exception reaches
        var edges = new (int Target, bool Unwind)[blocks][];
        for (int b = 0; b < blocks; b++)
        {
            var normal = new HashSet<int>(successors[b]);
            edges[b] = [.. normal.Order().Select(t => (t, false)), .. unwinds[b].Distinct().Where(t => !normal.Contains(t)).Order().Select(t => (t, true))];
        }

        if (broken) return;

        // A resumable function (an iterator's or an async function's step: its entry dispatches on its state) may read
        // what an earlier step wrote; a frame's reference words start null, so it reads null. Written somewhere is
        // what it needs. Any other function reads only what every path to the read wrote.
        ASLXInstruction[] entry = function.Blocks[0];
        if (entry.Length > 0 && (Op)entry[^1].Op == Op.Switch)
        {
            foreach (ASLXInstruction[] block in function.Blocks)
            {
                foreach (ASLXInstruction ip in block)
                {
                    foreach (ASLXOperand operand in ip.Operands)
                    {
                        if (operand.Kind == ASLXOperand.Register && definedBy[operand.Index] == -1)
                        {
                            fail($"{name}: register {operand.Index} is read and never written");
                            return;
                        }
                    }
                }
            }

            return;
        }

        DefinedBeforeUse(function, edges, fail);
    }

    // A forward must-be-defined analysis: a register read in a block is defined on every path from the entry to it.
    // Bit sets of the registers; each block's out-set only shrinks, so it ends within blocks × registers / 64 rounds.
    private static void DefinedBeforeUse(ASLXFunction function, (int Target, bool Unwind)[][] edges, Action<string> fail)
    {
        int blocks = function.Blocks.Length;
        int words = (function.RegisterCount + 63) / 64;
        if (words == 0) return;
        // Bound the product as well as the two dimensions. Each block keeps a bit per register.
        const int maxFlowWords = (64 << 20) / sizeof(ulong);
        if ((long)blocks * words > maxFlowWords)
        {
            throw new ASLXException($"{function.Name}: register data flow exceeds the verification budget");
        }

        var into = new ulong[blocks][];
        var reached = new bool[blocks];
        for (int b = 0; b < blocks; b++)
        {
            into[b] = new ulong[words];
            Array.Fill(into[b], ulong.MaxValue);
        }

        Array.Fill(into[0], 0UL);
        reached[0] = true;
        var queue = new Queue<int>();
        var queued = new bool[blocks];
        queue.Enqueue(0);
        queued[0] = true;
        var current = new ulong[words];
        long budget = (long)blocks * (words + 1) * 64 + 1024;
        while (queue.Count > 0)
        {
            if (--budget < 0) throw new ASLXException($"{function.Name}: its blocks cannot be checked in time");
            int b = queue.Dequeue();
            queued[b] = false;
            Array.Copy(into[b], current, words);

            // An unwind leaves from its instruction: what was defined before it is sure there, its own result is not
            foreach (ASLXInstruction ip in function.Blocks[b])
            {
                if ((ip.Flags & ASLXInstruction.HasUnwind) != 0) Meet(ip.Unwind, current);
                if ((ip.Flags & ASLXInstruction.HasResult) != 0 && (ip.Flags & ASLXInstruction.ResultIsSlot) == 0 && ip.Result < function.RegisterCount)
                {
                    current[ip.Result >> 6] |= 1UL << (ip.Result & 63);
                }
            }

            foreach ((int target, bool unwind) in edges[b])
            {
                if (!unwind) Meet(target, current);
            }
        }

        void Meet(int target, ulong[] leaving)
        {
            bool changed = false;
            if (!reached[target])
            {
                reached[target] = true;
                Array.Copy(leaving, into[target], words);
                changed = true;
            }
            else
            {
                for (int w = 0; w < words; w++)
                {
                    ulong meet = into[target][w] & leaving[w];
                    if (meet != into[target][w])
                    {
                        into[target][w] = meet;
                        changed = true;
                    }
                }
            }

            if (changed && !queued[target])
            {
                queued[target] = true;
                queue.Enqueue(target);
            }
        }

        for (int b = 0; b < blocks; b++)
        {
            if (!reached[b]) continue;
            Array.Copy(into[b], current, words);
            ASLXInstruction[] block = function.Blocks[b];
            for (int i = 0; i < block.Length; i++)
            {
                ASLXInstruction ip = block[i];
                foreach (ASLXOperand operand in ip.Operands)
                {
                    if (operand.Kind == ASLXOperand.Register && operand.Index < function.RegisterCount
                        && (current[operand.Index >> 6] & (1UL << (operand.Index & 63))) == 0)
                    {
                        fail($"{function.Name}: block {b}, instruction {i} reads register {operand.Index} before it is defined on every path");
                        return;
                    }
                }

                if ((ip.Flags & ASLXInstruction.HasResult) != 0 && (ip.Flags & ASLXInstruction.ResultIsSlot) == 0 && ip.Result < function.RegisterCount)
                {
                    current[ip.Result >> 6] |= 1UL << (ip.Result & 63);
                }
            }
        }
    }
}
