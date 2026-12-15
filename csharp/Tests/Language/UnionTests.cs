namespace ASL.Tests.Language;

using ASL.Semantics;

/// <summary>Unions of object types and values for destructured parameters: a field every member has is read, one only
/// some have is an error until a check on a field they all have (`kind`) narrows it; a value of an object type (not
/// only a literal) goes where its fields are destructured, a field it leaves out taking the default. Each case returns
/// what it computed; it has to be exactly this.</summary>
public class UnionTests
{
    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("function f(sh: Shape): double { return sh.r; }", "'r' is not a member of every type")]
    [InlineData("function f(sh: Shape): double { if (sh.kind == \"circle\") { const t: string = sh.r; } return 0.0; }", "cannot convert 'double' to 'string'")]
    [InlineData("function f(sh: Shape): double { if (sh.kind == \"circle\") { return sh.s; } return 0.0; }", "has no member 's'")]
    [InlineData("const bad: Shape = { kind: \"triangle\", r: 1.0 };", "none of")]
    [InlineData("const bad: Shape = { kind: \"circle\", s: 1.0 };", "none of")]
    public void WhatAMemberMayNotHaveIsAnError(string body, string named)
    {
        var compilation = new Compilation();
        compilation.AddSource(new SourceFile("m.asl", "type Shape = { kind: \"circle\", r: double } | { kind: \"square\", s: double }; " + body + " return 0;"));
        compilation.Declare();
        compilation.BindBodies();
        List<string> errors = [.. compilation.Diagnostics.Items.Where(d => d.Severity >= Severity.Error).Select(d => d.Format())];
        Assert.NotEmpty(errors);
        Assert.Contains(named, errors[0], StringComparison.Ordinal);
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["u01_narrowed_by_kind"] = ("""3.0 c1.0 true circle|4.0 s2.0 false square|6.0 r2.0 false rect|""", """
            type Shape = { kind: "circle", r: double } | { kind: "square", s: double } | { kind: "rect", w: double, h: double };
            function area(sh: Shape): double
            {
                if (sh.kind == "circle") return sh.r * sh.r * 3.0;
                if (sh.kind == "square") return sh.s * sh.s;
                return sh.w * sh.h;
            }
            function name(sh: Shape): string { switch (sh.kind) { case "circle": return "c" + sh.r; case "square": return "s" + sh.s; default: return "r" + sh.w; } }
            function round(sh: Shape): bool { return sh.kind != "circle" ? false : sh.r > 0.0; }
            const all: Shape[] = [{ kind: "circle", r: 1.0 }, { kind: "square", s: 2.0 }, { kind: "rect", w: 2.0, h: 3.0 }];
            let text = "";
            foreach (const sh in all) text += area(sh) + " " + name(sh) + " " + round(sh) + " " + sh.kind + "|";
            return text;
            """),
        ["u02_a_value_for_destructured_props"] = ("""1x3false 2q3false 4x9false 5L1true 6x3false 7h3false 9 null""", """
            type Opts = { width?: int, label?: string, on?: bool };
            function f(n: int, { width = 3, label = "x", on = false }: Opts): string { return n + label + width + on; }
            function g({ width, label }: Opts): string { return "" + width + label; }
            const o: Opts = { width: 9 };
            const full: Opts = { width: 1, label: "L", on: true };
            const none: Opts = {};
            class Holder { public opts: Opts = { label: "h" }; public function show(): string { return f(7, self.opts); } }
            return f(1) + " " + f(2, { label: "q" }) + " " + f(4, o) + " " + f(5, full) + " " + f(6, none) + " " + new Holder().show() + " " + g(o) + " " + g(none);
            """),
        ["u03_a_conditional_of_two_types_is_their_union"] = ("string s int 3", """
            function pick(text: bool): string
            {
                const v = text ? "s" : 3;
                return v is string ? "string " + v : "int " + v;
            }
            return pick(true) + " " + pick(false);
            """),
        ["u04_a_list_of_different_objects_keeps_their_fields"] = ("""[{"width":4,"color":"red"},{"color":"blue"}] [{"color":"blue"},{"width":4,"color":"red"}] [{"color":"blue"},{"width":4,"color":"red"},null] [{"p":{"width":4,"color":"red"}},{"p":{"color":"x"}}] [[{"width":4,"color":"red"}],[{"color":"x"}]] red/blue 5""", """
            const base = { width: 4, color: "red" };
            const list = [base, { color: "blue" }];
            const spread = [{ color: "blue" }, ...[base], null];
            const inner = [{ p: base }, { p: { color: "x" } }];
            const nested = [[base], [{ color: "x" }]];
            const alike = [base, { width: 1, color: "z" }];
            return JSON.stringify(list) + " " + JSON.stringify([{ color: "blue" }, base]) + " " + JSON.stringify(spread) + " " + JSON.stringify(inner)
                + " " + JSON.stringify(nested) + " " + list.map(i => i.color).join("/") + " " + (alike[0].width + alike[1].width);
            """),
    };
}
