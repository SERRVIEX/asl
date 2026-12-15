namespace ASL.Tests.Unit;

using ASL.Semantics;

/// <summary>The type model everything above the parser is written against.</summary>
public class TypeSystemTests
{
    private static TypeSymbol Type(string name, AggregateKind kind = AggregateKind.Class)
        => new(name, kind);

    [Fact]
    public void TheSameTypeIsTheSameInstance()
    {
        // Interning is what lets every other comparison be by reference. Without it List<int>
        // written in two files would be equal but not the same, and an overload could resolve
        // differently depending on where it was called from.
        var types = new TypeSystem();
        TypeSymbol list = Type("List");

        Assert.Same(types.Aggregate(list, [types.Int]), types.Aggregate(list, [types.Int]));
        Assert.NotSame(types.Aggregate(list, [types.Int]), types.Aggregate(list, [types.String]));
        Assert.Same(types.Array(types.Int), types.Array(types.Int));
        Assert.NotSame(types.Array(types.Int), types.Array(types.Int, 2));
    }

    [Fact]
    public void PrimitivesAreClassifiedTheWayArithmeticNeeds()
    {
        var types = new TypeSystem();

        Assert.True(types.Int.IsNumeric);
        Assert.True(types.Double.IsFloatingPoint);
        Assert.True(types.Char.IsIntegral);

        // char counts as integral because it is a code point that can be done arithmetic on; bool
        // does not, which is what stops `true + 1`.
        Assert.False(types.Bool.IsIntegral);
        Assert.False(types.Bool.IsNumeric);
    }

    [Fact]
    public void ValueAndReferenceFollowTheAggregateKind()
    {
        var types = new TypeSystem();

        Assert.True(types.Aggregate(Type("Point", AggregateKind.Struct)).IsValueType);
        Assert.True(types.Aggregate(Type("Colour", AggregateKind.Enum)).IsValueType);
        Assert.True(types.Aggregate(Type("Entity")).IsReferenceType);
        Assert.True(types.Array(types.Int).IsReferenceType);
        Assert.True(types.Int.IsValueType);
    }

    [Fact]
    public void WrappingAReferenceInNullableGivesBackTheReference()
    {
        // A reference can already be null, so wrapping one would create a second spelling of the
        // same thing and two types that are equal but not the same.
        var types = new TypeSystem();
        ASLType entity = types.Aggregate(Type("Entity"));

        Assert.Same(entity, types.Nullable(entity));
        Assert.IsType<NullableType>(types.Nullable(types.Int));
    }

    [Fact]
    public void SubstitutionReachesInsideArraysAndGenericArguments()
    {
        // A field of type List<T>[] in a Box<int> has to come out as List<int>[], without the
        // field's declaration knowing anything about instantiation.
        var types = new TypeSystem();
        var parameter = new TypeParameterSymbol("T", 0);
        ASLType t = types.Parameter(parameter);

        ASLType declared = types.Array(types.Aggregate(Type("List"), [t]));
        ASLType substituted = types.Substitute(declared, [types.Int]);

        var array = Assert.IsType<ArrayType>(substituted);
        var list = Assert.IsType<AggregateType>(array.Element);
        Assert.Same(types.Int, list.TypeArguments[0]);
    }

    [Fact]
    public void SubstitutionReturnsTheSameInstanceWhenNothingChanged()
    {
        // So a non-generic type costs nothing to substitute through, which happens on every member
        // of every instantiation.
        var types = new TypeSystem();
        ASLType concrete = types.Array(types.Int);

        Assert.Same(concrete, types.Substitute(concrete, [types.String]));
    }

    [Fact]
    public void DerivedMembersHideBaseOnesOfTheSameName()
    {
        // Returning both would let overload resolution consider a member the language says is not
        // visible.
        var types = new TypeSystem();
        TypeSymbol baseType = Type("Base");
        baseType.Members.Add(new FieldSymbol("value", types.Int));

        TypeSymbol derived = Type("Derived");
        derived.BaseType = types.Aggregate(baseType);
        derived.Members.Add(new FieldSymbol("value", types.String));

        Symbol found = Assert.Single(derived.Lookup("value"));
        Assert.Same(types.String, Assert.IsType<FieldSymbol>(found).Type);
    }

    [Fact]
    public void LookupReachesTheBaseWhenTheDerivedTypeDoesNotDeclareTheName()
    {
        var types = new TypeSystem();
        TypeSymbol baseType = Type("Base");
        baseType.Members.Add(new FieldSymbol("inherited", types.Int));

        TypeSymbol derived = Type("Derived");
        derived.BaseType = types.Aggregate(baseType);

        Assert.Single(derived.Lookup("inherited"));
        Assert.Empty(derived.Lookup("missing"));
    }

    [Fact]
    public void DerivesFromFollowsBothTheBaseChainAndInterfaces()
    {
        var types = new TypeSystem();
        TypeSymbol shape = Type("IShape", AggregateKind.Interface);
        TypeSymbol baseType = Type("Base");
        baseType.Interfaces = [types.Aggregate(shape)];

        TypeSymbol derived = Type("Derived");
        derived.BaseType = types.Aggregate(baseType);

        Assert.True(derived.DerivesFrom(baseType));
        Assert.True(derived.DerivesFrom(shape));
        Assert.True(derived.DerivesFrom(derived));
        Assert.False(baseType.DerivesFrom(derived));
    }

    [Fact]
    public void ASignatureIsNameAndParametersAndNotTheReturnType()
    {
        // Two methods differing only in what they return could not be told apart at a call site, so
        // a signature that included the return type would let them coexist.
        var types = new TypeSystem();

        var first = new MethodSymbol(SymbolKind.Method, "get")
        {
            ReturnType = types.Int,
            Parameters = [new ParameterSymbol("i", types.Int, 0)],
        };

        var second = new MethodSymbol(SymbolKind.Method, "get")
        {
            ReturnType = types.String,
            Parameters = [new ParameterSymbol("i", types.Int, 0)],
        };

        Assert.Equal(first.Signature, second.Signature);
    }

    [Fact]
    public void AQualifiedNameWalksTheContainers()
    {
        var module = new ModuleSymbol("Game.Systems");
        TypeSymbol type = Type("Mover");
        type.Container = module;

        var method = new MethodSymbol(SymbolKind.Method, "step") { Container = type };

        Assert.Equal("Game.Systems.Mover.step", method.QualifiedName);
    }
}
