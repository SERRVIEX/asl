namespace ASL.Tests.Unit;

using ASL.Bytecode;
using ASL.Forge;
using ASL.Image;
using ASL.Semantics;

[Collection("Limits")]
public class ForgeArrayFieldTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void SingleUseArrayElementAndNumericFieldUseOneHandler(bool structure, bool real)
    {
        using ForgeFunction forge = Compile(ReadField(structure, real));
        Assert.Equal(2, forge.InstructionCount); // array + field, then return
        Assert.Contains("array field", forge.Listing, StringComparison.Ordinal);
    }

    [Fact]
    public void AnotherUseOfTheElementKeepsItsOriginalLoad()
    {
        BytecodeFunction function = ReadField(false, false);
        BytecodeBlock entry = function.Blocks[0];
        BytecodeInstruction firstRead = entry.Instructions[1];
        var secondRead = new BytecodeInstruction
        {
            Op = Op.FieldLoad, Type = BytecodeType.Int,
            Result = function.NextRegister(), Symbol = firstRead.Symbol,
        };
        secondRead.Operands.Add(firstRead.Operands[0]);
        entry.Instructions.Insert(2, secondRead);
        using ForgeFunction forge = Compile(function);
        Assert.Equal(4, forge.InstructionCount);
        Assert.DoesNotContain("array field", forge.Listing, StringComparison.Ordinal);
    }

    [Fact]
    public void DifferentExceptionEdgesCannotBeCombined()
    {
        BytecodeFunction function = ReadField(false, false);
        BytecodeBlock caught = function.AddBlock("caught");
        var ret = new BytecodeInstruction { Op = Op.Ret, Type = BytecodeType.Int };
        ret.Operands.Add(BytecodeOperand.Immediate(-1));
        caught.Instructions.Add(ret);
        function.Blocks[0].Instructions[0].Unwind = caught;
        using ForgeFunction forge = Compile(function);
        Assert.DoesNotContain("array field", forge.Listing, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("byte", "(byte)255", "255")]
    [InlineData("int", "-2147483647", "-2147483647")]
    [InlineData("long", "-9876543210L", "-9876543210")]
    [InlineData("float", "(float)-1.25", "-1.25")]
    [InlineData("double", "-1.25", "-1.25")]
    public void ClassAndStructArrayFieldsRetainTheirWidthsInSourceAndImages(string type, string value, string expected)
    {
        string source = $$"""
            class Base { public padding: long = 17; public value: {{type}}; }
            class Item extends Base { public extra: int = 29; }
            struct Pair { public padding: long = 31; public value: {{type}}; }
            function objectValue(items: Item[], i: int): {{type}} { return items[i].value; }
            function structValue(items: Pair[], i: int): {{type}} { return items[i].value; }
            const item = new Item();
            item.value = {{value}};
            const pair = new Pair();
            pair.value = {{value}};
            const objects = [item];
            const pairs = [pair];
            const copy = pairs[0];
            copy.value = ({{type}})9;
            return $"{objectValue(objects, 0)} {structValue(pairs, 0)} {copy.value} {objects[0].padding} {objects[0].extra} {pairs[0].padding}";
            """;
        var options = new ASLOptions { FileName = "array-fields.asl", Listings = true };
        byte[] bytes = ASLX.Compile(source, options).Bytes;
        foreach (bool image in new[] { false, true })
        {
            using ASLScript script = image ? ASLScript.Load(bytes, options) : ASLScript.Forge(source, options);
            string copied = type is "float" or "double" ? "9.0" : "9";
            Assert.Equal($"{expected} {expected} {copied} 17 29 31", script.Run());
            Assert.Contains("array field", Listing(script), StringComparison.Ordinal);
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void NullRangeAndElementFaultsPreserveOrderAndMessages(bool image)
    {
        const string source = """
            class Item { public value: double; }
            let evaluations = 0;
            function index(value: int): int { evaluations++; return value; }
            function read(items: Item[], i: int): double { return items[index(i)].value; }
            const empty = new Item[1];
            let errors = "";
            try { read(null, -1); } catch (NullReferenceException e) { errors += e.message() + "|"; }
            try { read(empty, -1); } catch (OutOfRangeException e) { errors += e.message() + "|"; }
            try { read(empty, 1); } catch (OutOfRangeException e) { errors += e.message() + "|"; }
            try { read(empty, 0); } catch (NullReferenceException e) { errors += e.message() + "|"; }
            return errors + evaluations;
            """;
        var options = new ASLOptions { FileName = "array-field-faults.asl", Listings = true };
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source, options).Bytes, options) : ASLScript.Forge(source, options);
        Assert.Equal("the array was null|index -1 is outside an array of 1|index 1 is outside an array of 1|'value' was read through a null|4", script.Run());
        Assert.Contains("array field", Listing(script), StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("float")]
    [InlineData("double")]
    public void FloatingFieldsKeepNaNInfinityAndNegativeZero(string type)
    {
        using ASLScript script = ASLScript.Forge($$"""
            struct Item { public value: {{type}}; }
            function read(items: Item[], i: int): {{type}} { return items[i].value; }
            const items = new Item[4];
            items[0].value = ({{type}})(0.0 / 0.0);
            items[1].value = ({{type}})(1.0 / 0.0);
            items[2].value = ({{type}})(-1.0 / 0.0);
            items[3].value = ({{type}})-0.0;
            return $"{double.isNaN(read(items, 0))} {read(items, 1)} {read(items, 2)} {1.0 / read(items, 3)}";
            """);
        Assert.Equal("true Infinity -Infinity -Infinity", script.Run());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void ArraysAndTheirInteriorElementsSurviveCollectionsBeforeFieldReads(bool image)
    {
        const string source = """
            struct Leaf { public value: int; public text: string; }
            struct Branch { public leaf: Leaf; public value: double; }
            function index(): int
            {
                for (let i = 0; i < 40; i++) { const temporary = new int[100]; temporary[0] = i; }
                return 1;
            }
            function run(): string
            {
                const items = new Branch[2];
                items[1].value = -1.25;
                items[1].leaf.value = 37;
                items[1].leaf.text = "alive";
                const number = items[index()].value;
                const leaf = items[index()].leaf;
                return $"{number} {leaf.value} {leaf.text}";
            }
            return run();
            """;
        using ASLScript script = image ? ASLScript.Load(ASLX.Compile(source).Bytes) : ASLScript.Forge(source);
        Sweeper.ForcedThreshold = 128;
        try { Assert.Equal("-1.25 37 alive", script.Run()); }
        finally { Sweeper.ForcedThreshold = null; }
    }

    private static BytecodeFunction ReadField(bool structure, bool real)
    {
        var types = new TypeSystem();
        var owner = new TypeSymbol("Item", structure ? AggregateKind.Struct : AggregateKind.Class);
        var field = new FieldSymbol("value", real ? types.Double : types.Int) { Container = owner };
        owner.Members.Add(field);
        BytecodeType type = real ? BytecodeType.Double : BytecodeType.Int;
        var function = new BytecodeFunction(null, "arrayField") { ReturnType = type };
        function.ParameterTypes.AddRange([BytecodeType.Pointer, BytecodeType.Int]);
        BytecodeBlock entry = function.AddBlock("entry");
        int element = function.NextRegister(), result = function.NextRegister();
        var load = new BytecodeInstruction
        {
            Op = Op.ArrayLoad,
            Type = new BytecodeType(structure ? BytecodeTypeKind.Struct : BytecodeTypeKind.Ptr, owner),
            Result = element,
        };
        load.Operands.AddRange([BytecodeOperand.Parameter(0), BytecodeOperand.Parameter(1)]);
        entry.Instructions.Add(load);
        var read = new BytecodeInstruction { Op = Op.FieldLoad, Type = type, Result = result, Symbol = field };
        read.Operands.Add(BytecodeOperand.Register(element));
        entry.Instructions.Add(read);
        var ret = new BytecodeInstruction { Op = Op.Ret, Type = type };
        ret.Operands.Add(BytecodeOperand.Register(result));
        entry.Instructions.Add(ret);
        return function;
    }

    private static ForgeFunction Compile(BytecodeFunction function)
    {
        foreach (BytecodeBlock block in function.Blocks) block.Freeze();
        var module = new ForgeModule(null) { KeepListings = true };
        ForgeFunction? forge = module.Compile(function, out string? reason);
        if (forge is null)
        {
            module.Dispose();
            throw new Xunit.Sdk.XunitException(reason);
        }
        forge.OwnsModule = true;
        return forge;
    }

    private static string Listing(ASLScript script) => string.Join("\n", ForgeListing.Of(script).Select(item => item.Listing));
}
