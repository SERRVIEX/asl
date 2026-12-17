namespace ASL.Tests.Unit;

/// <summary>ASLExpression: one expression over named numbers, as a game's conditions and curves are.</summary>
public class ExpressionTests
{
    [Theory]
    [InlineData("1 + 2 * 3", 7.0)]
    [InlineData("(1 + 2) * 3", 9.0)]
    [InlineData("10 / 4", 2.5)]
    [InlineData("2 > 1 ? 10 : 20", 10.0)]
    [InlineData("pow(2, 10)", 1024.0)]
    [InlineData("sqrt(81) + abs(-3)", 12.0)]
    [InlineData("min(3, 7) + max(3, 7)", 10.0)]
    [InlineData("floor(2.7) + ceil(2.1) + round(2.5)", 8.0)]
    [InlineData("sign(-4) + sign(0) + sign(9)", 0.0)]
    [InlineData("deg(rad(90))", 90.0)]
    public void ConstantsAndTheShortFormsGiveTheirValues(string expression, double expected)
    {
        using var compiled = ASLExpression.Compile(expression);
        Assert.Equal(expected, compiled.Evaluate(), 9);
    }

    [Fact]
    public void VariablesAreNamedAndPassedInOrder()
    {
        using var expression = ASLExpression.Compile("a * 100 + b * 10 + c", "a", "b", "c");
        Assert.Equal(123.0, expression.Evaluate(1, 2, 3));
        Assert.Equal(321.0, expression.Evaluate(3, 2, 1));
        Assert.Equal(["a", "b", "c"], expression.Variables);
    }

    [Fact]
    public void VexSpellingsWork()
    {
        using var hot = ASLExpression.Compile("clamp((this.temp - 0.3) * 2, 0, 1) > 0.5 and this.y > 40", "temp", "y");
        Assert.True(hot.IsCondition);
        Assert.True(hot.IsTrue(0.9, 50));
        Assert.False(hot.IsTrue(0.9, 10));
        Assert.False(hot.IsTrue(0.2, 50));

        using var either = ASLExpression.Compile("a > 5 or not (b > 5)", "a", "b");
        Assert.Equal(1.0, either.Evaluate(6, 9));
        Assert.Equal(1.0, either.Evaluate(1, 1));
        Assert.Equal(0.0, either.Evaluate(1, 9));
    }

    [Theory]
    [InlineData(-1.0, 0.0)]
    [InlineData(0.0, 0.0)]
    [InlineData(0.25, 0.15625)]
    [InlineData(0.5, 0.5)]
    [InlineData(1.0, 1.0)]
    [InlineData(2.0, 1.0)]
    public void SmoothstepAndLerpAreTheShaderOnes(double t, double expected)
    {
        using var smooth = ASLExpression.Compile("smoothstep(0, 1, t)", "t");
        Assert.Equal(expected, smooth.Evaluate(t), 12);
        using var mix = ASLExpression.Compile("lerp(10, 20, t)", "t");
        Assert.Equal(10 + (10 * t), mix.Evaluate(t), 12);
    }

    [Fact]
    public void TrigonometryMatchesDotNet()
    {
        using var wave = ASLExpression.Compile("sin(t * 3) * 0.5 + 0.5 + cos(t) + tan(t / 4) + atan2(t, 2)", "t");
        for (double t = -3; t <= 3; t += 0.37)
        {
            double expected = (Math.Sin(t * 3) * 0.5) + 0.5 + Math.Cos(t) + Math.Tan(t / 4) + Math.Atan2(t, 2);
            Assert.Equal(expected, wave.Evaluate(t), 12);
        }
    }

    [Fact]
    public void ManyVariablesGoThroughASpan()
    {
        using var sum = ASLExpression.Compile("a + b + c + d + e + f", "a", "b", "c", "d", "e", "f");
        Assert.Equal(21.0, sum.Evaluate([1, 2, 3, 4, 5, 6]));
    }

    [Fact]
    public void RealDivisionByZeroIsInfinityNotAFault()
    {
        using var divide = ASLExpression.Compile("x / y", "x", "y");
        Assert.Equal(double.PositiveInfinity, divide.Evaluate(1, 0));
        Assert.True(double.IsNaN(divide.Evaluate(0, 0)));
    }

    [Fact]
    public void TheWrongNumberOfValuesIsRefused()
    {
        using var expression = ASLExpression.Compile("a + b", "a", "b");
        Assert.Throws<ArgumentException>(() => expression.Evaluate(1));
    }

    [Theory]
    [InlineData("1 +")]
    [InlineData("nope(3)")]
    [InlineData("x * 2")]
    public void ANonsenseExpressionDoesNotCompile(string expression)
        => Assert.Throws<ASLCompileException>(() => ASLExpression.Compile(expression));

    [Theory]
    [InlineData("sin(anim_time * 6) * speed * 20", "anim_time,speed")]
    [InlineData("this.look_pitch > 10 and not flying ? Math.PI() : speed", "look_pitch,flying,speed")]
    [InlineData("clamp(health, 0, 1) + health * 2 + 3", "health")]
    [InlineData("true or false", "")]
    public void TheNamesAreTheVariablesItReads(string expression, string names)
        => Assert.Equal(names.Length == 0 ? [] : names.Split(','), ASLExpression.Names(expression));

    [Fact]
    public void FlagsAreYesOrNoPassedAsNumbers()
    {
        using var night = ASLExpression.Compile("not is_day and random < 0.5", ["is_day", "random"], ["is_day"]);
        Assert.True(night.IsCondition);
        Assert.True(night.IsTrue(0, 0.2));
        Assert.False(night.IsTrue(1, 0.2));
        Assert.False(night.IsTrue(0, 0.7));

        using var lift = ASLExpression.Compile("on_ground ? 0 : 20 + speed", ["on_ground", "speed"], ["on_ground"]);
        Assert.False(lift.IsCondition);
        Assert.Equal(0.0, lift.Evaluate(1, 3));
        Assert.Equal(23.0, lift.Evaluate(0, 3));
        Assert.Equal(0.0, lift.Evaluate(5, 3));
    }

    [Fact]
    public void ABrokenConditionSaysWhatIsWrongInIt()
    {
        var failed = Assert.Throws<ASLCompileException>(() => ASLExpression.Compile("not on_ground and nope", ["on_ground"], ["on_ground"]));
        Assert.Single(failed.Errors);
        Assert.Equal("nope", "not on_ground and nope".Substring(failed.Errors[0].Span.Start, failed.Errors[0].Span.Length));
    }

    [Theory]
    [InlineData("t + nope(3)", 5, "nope")]
    [InlineData("t > 1 and nope", 11, "nope")]
    [InlineData("not t2 + 1", 5, "t2")]
    public void AnErrorPointsAtTheExpressionAsWritten(string expression, int column, string what)
    {
        var failed = Assert.Throws<ASLCompileException>(() => ASLExpression.Compile(expression, "t"));
        Diagnostic first = failed.Errors[0];
        Assert.Equal("expression", first.File!.Name);
        Assert.Equal(new LineColumn(1, column), first.File.PositionOf(first.Span.Start));
        Assert.Equal(what, expression.Substring(first.Span.Start, first.Span.Length));
    }
}

/// <summary>What expressions cost in memory, measured with nothing else running.</summary>
[Collection("Limits")]
public class ExpressionMemoryTests
{
    [Fact]
    public void ThousandsOfExpressionsComeAndGoWithoutGrowing()
    {
        // Compiling every function ahead of time (HostCode) loads code for each expression, which stays
        if (ASL.Forge.ForgeCompiled.Missing is not null) return;

        // Measured as a trend after warming up, so what other tests left behind does not count
        static long Heap()
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            return GC.GetTotalMemory(true);
        }

        static void Many(int from, int count)
        {
            for (int i = from; i < from + count; i++)
            {
                using var expression = ASLExpression.Compile("x * " + i + " + y", "x", "y");
                Assert.Equal((2.0 * i) + 1, expression.Evaluate(2, 1));
            }
        }

        // Two windows after warming up: a leak grows in both, the host's own warm-up in one at most
        Many(0, 2000);
        long start = Heap();
        Many(2000, 2000);
        long middle = Heap();
        Many(4000, 2000);
        long grown = Math.Min(middle - start, Heap() - middle);
        Assert.True(grown < 1L << 19, $"grew {grown} bytes over 2000 more expressions, in both windows");
    }
}
