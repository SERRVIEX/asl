namespace ASL.Tests.Language;

/// <summary>The short spellings a game script is written in: <c>$"…"</c>, <c>?.</c>, <c>=&gt;</c>.</summary>
public class SugarTests
{
    private const string Pets = """
        import { List, Map } from System.Collections;
        import { Func, Action, Random } from System;
        class Pet
        {
            public name: string; public friend: Pet; public age: int;
            public Pet(n: string, a: int) { self.name = n; self.age = a; }
            public function hi(): string { return "hi " + self.name; }
        }

        """;

    private static object? Run(string body)
    {
        using ASLScript script = ASLScript.Forge(Pets + body, new ASLOptions { FileName = "sugar.asl" });
        return script.Run();
    }

    [Theory]
    [InlineData("const hp = 7; return $\"hp {hp}\";", "hp 7")]
    [InlineData("const a = 2; const b = 3; return $\"{a} + {b} = {a + b}\";", "2 + 3 = 5")]
    [InlineData("return $\"{{not a hole}}\";", "{not a hole}")]
    [InlineData("return $\"\";", "")]
    [InlineData("const x = 1.5; const ok = true; return $\"{x}|{ok}\";", "1.5|true")]
    [InlineData("const name = \"rex\"; return $\"{name.length}:{name}\";", "3:rex")]
    [InlineData("const n = 3; return $\"{(n > 2 ? \"many\" : \"few\")}\";", "many")]
    [InlineData("return $\"tab\\tquote\\\"\";", "tab\tquote\"")]
    [InlineData("return $\"{new Pet(\"bo\", 1).hi()}!\";", "hi bo!")]
    public void InterpolationJoinsTextAndValues(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const a = [1, 2]; const b = [...a, 3]; return $\"{b.length}{b[2]}\";", "33")]
    [InlineData("const a = [1, 2]; const b = [0, ...a, ...a, 9]; return string.join(\",\", b);", "0,1,2,1,2,9")]
    [InlineData("const a = [1, 2]; const c: double[] = [0.5, ...a]; return $\"{c[0] + c[2]}\";", "2.5")]
    [InlineData("const l = new List<int> { 4, 5 }; const d = [...l, 6]; return $\"{d.length}{d[0]}\";", "34")]
    [InlineData("const k = [...\"hi\"]; return $\"{k.length}\";", "2")]
    [InlineData("const j: any = JSON.parse(\"[7, 8]\"); const h = [...j, 9]; return $\"{h.length}\";", "3")]
    [InlineData("const a = [1, 2]; const copy = [...a]; copy[0] = 9; return $\"{a[0]}{copy[0]}\";", "19")]
    [InlineData("const pets = [new Pet(\"bo\", 1)]; const all = [...pets, new Pet(\"rex\", 2)]; return all[1].name;", "rex")]
    public void SpreadPutsItemsInTheirPlace(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const p = new Pet(\"rex\", 3); const { name, age } = p; return $\"{name}{age}\";", "rex3")]
    [InlineData("const o = { a: 1, b: \"x\" }; const { a, b: label } = o; return $\"{a}{label}\";", "1x")]
    [InlineData("const o = { a: 1, b: 2, c: 3 }; const { a, ...rest } = o; return JSON.stringify(rest);", "{\"b\":2,\"c\":3}")]
    [InlineData("const o = { a: { b: [5, 6] } }; const { a: { b: [, second] } } = o; return $\"{second}\";", "6")]
    [InlineData("const j: any = JSON.parse(\"{\\\"a\\\": 1, \\\"d\\\": 3}\"); const { a, ...others } = j; return $\"{a} {JSON.stringify(others)}\";", "1 {\"d\":3}")]
    [InlineData("const [x, y = 9, ...more] = [1, 2, 3, 4]; return $\"{x}{y}{more.length}\";", "122")]
    [InlineData("const [p, q = 7] = [5]; return $\"{p}{q}\";", "57")]
    [InlineData("const l = new List<int> { 10, 20, 30 }; const [first, ...others] = l; return $\"{first}{others.length}\";", "102")]
    [InlineData("let { age } = new Pet(\"bo\", 1); age = age + 1; return $\"{age}\";", "2")]
    public void DestructuringTakesValuesApart(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const t: [int, string] = [1, \"a\"]; const n: int = t[0]; const s: string = t[1]; return $\"{n + 1}{s}\";", "2a")]
    [InlineData("function pair(): [string, int] { return [\"x\", 3]; } const [name, count] = pair(); return $\"{name}{count * 2}\";", "x6")]
    [InlineData("const pairs: [string, int][] = [[\"a\", 1], [\"b\", 2]]; let total = 0; foreach (const p in pairs) { total += p[1]; } return $\"{total}\";", "3")]
    [InlineData("const t: [int, string, bool] = [1, \"x\", true]; return JSON.stringify(t) + t.length;", "[1,\"x\",true]3")]
    [InlineData("const t: [int, string] = [1, \"a\"]; const all: (int | string)[] = t; return $\"{all.length}\";", "2")]
    public void TuplesHoldATypeForEachItem(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const pairs: [string, int][] = [[\"a\", 1], [\"b\", 2]]; let t = \"\"; foreach (const [k, v] in pairs) { t += k + (v * 2); } return t;", "a2b4")]
    [InlineData("const o: any = { a: 1, b: \"x\" }; let t = \"\"; foreach (const [k, v] in Object.entries(o)) { t += $\"{k}={v};\"; } return t;", "a=1;b=x;")]
    [InlineData("const m = new Map<string, int>(); m.set(\"x\", 3); let t = \"\"; foreach (const [k, v] in m) { t += k + v; } return t;", "x3")]
    public void ForeachTakesEachElementApart(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("return \"a-b-c\".replaceAll(\"-\", \"+\");", "a+b+c")]
    [InlineData("return \"7\".padStart(3, \"0\") + \"|\" + \"ab\".padEnd(4) + \"|\";", "007|ab  |")]
    [InlineData("return $\"{\"abc\".at(-1)} {\"abc\".at(5) == null} {\"abc\".at(0)}\";", "c true a")]
    [InlineData("return $\"{\"file.json\".slice(-4)} {\"file.json\".slice(0, 4)} {\"abc\".slice(1, -1)} [{\"abc\".slice(5)}]\";", "json file b []")]
    [InlineData("return $\"{\"ab\".repeat(3)} {\"a/b/c\".lastIndexOf(\"/\")} [{\"  a \".trimStart()}] [{\" a  \".trimEnd()}] {\"abc\".includes(\"bc\")}\";", "ababab 3 [a ] [ a] true")]
    [InlineData("const names = [\"b\", \"c\", \"a\"]; names.sort((x, y) => x.localeCompare(y)); return names.join(\",\");", "a,b,c")]
    public void StringsHaveTypeScriptsMethods(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("return $\"{Object.values({ a: 1, b: 2 }).length} {JSON.stringify(Object.values({ a: 1, b: \"x\" }))}\";", "2 [1,\"x\"]")]
    [InlineData("return JSON.stringify(Object.entries({ a: 1, b: \"x\" }));", "[[\"a\",1],[\"b\",\"x\"]]")]
    [InlineData("return JSON.stringify(Object.fromEntries([[\"a\", 1], [\"b\", true]]));", "{\"a\":1,\"b\":true}")]
    [InlineData("const o: any = { a: 1 }; Object.assign(o, { b: 2 }); return JSON.stringify(o);", "{\"a\":1,\"b\":2}")]
    public void ObjectHasValuesAndEntries(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const p: Record<string, int> = { wheat: 3, corn: 5 }; p[\"rice\"] = 7; p.wheat = 4; p[\"corn\"] += 10; let t = 0; foreach (const k in Object.keys(p)) { t += p[k]; } return $\"{t} {JSON.stringify(p)}\";", "26 {\"wheat\":4,\"corn\":15,\"rice\":7}")]
    [InlineData("const s: { [name: string]: double } = { a: 1, b: 2.5 }; return $\"{s.a + s[\"b\"]}\";", "3.5")]
    [InlineData("type Shop = { name: string, stock: Record<string, int> }; const shop: Shop = JSON.parse(\"{\\\"name\\\":\\\"s\\\",\\\"stock\\\":{\\\"apple\\\":4}}\"); return $\"{shop.stock.apple + 1}\";", "5")]
    [InlineData("type Side = \"left\" | \"right\"; const r: Record<Side, int> = { left: 1, right: 2 }; return $\"{r.left + r[\"right\"]}\";", "3")]
    [InlineData("function first<T>(r: Record<string, T>, k: string): T { return r[k]; } const r: Record<string, int> = { a: 4 }; return $\"{first(r, \"a\") + 1}\";", "5")]
    [InlineData("const r: Record<string, int> = {}; const l = new List<Record<string, int>>(); l.add(r); l[0][\"x\"] = 2; return $\"{r.x} {r[\"none\"]}\";", "2 0")]
    public void RecordsAreObjectsOfFieldsNamedWhenTheyRun(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("const r: Record<string, int> = { a: \"x\" };")]
    [InlineData("type Side = \"left\" | \"right\"; const r: Record<Side, int> = { up: 1 };")]
    [InlineData("const r: Record<string, int> = { a: 1 }; r[\"b\"] = \"no\";")]
    [InlineData("const r: Record<string, int> = { a: 1 }; const n: int = r;")]
    [InlineData("const r: Record<int, int> = {};")]
    [InlineData("const r: { [k: string]: int, x: int } = { x: 1 };")]
    public void RecordsAreChecked(string body) => Assert.Throws<ASLCompileException>(() => Run(body));

    [Theory]
    [InlineData("class Card { public title = \"wheat\"; } class Tool { public power = 3; } function isCard(x: any): x is Card { return x is Card; } function f(t: Card | Tool): string { if (isCard(t)) { return t.title; } return $\"p{t.power}\"; } return f(new Card()) + f(new Tool());", "wheatp3")]
    [InlineData("type Fish = { kind: \"fish\", weight: int }; type Bird = { kind: \"bird\", wings: int }; function isFish(a: Fish | Bird): a is Fish { return a.kind == \"fish\"; } function say(a: Fish | Bird): string { return isFish(a) ? $\"f{a.weight}\" : $\"b{a.wings}\"; } return say({ kind: \"bird\", wings: 2 }) + say({ kind: \"fish\", weight: 5 });", "b2f5")]
    public void TypePredicatesNarrowWhereTheyAreTrue(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("type Item = { name: string, price: int }; const k: keyof Item = \"price\"; const item: Item = { name: \"w\", price: 3 }; return $\"{k} {item[k]}\";", "price 3")]
    [InlineData("class Hero { public health = 10; public level: int { get; set; } = 1; private secret = 1; } const k: keyof Hero = \"level\"; return k;", "level")]
    public void KeyofNamesATypesFields(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("function f(x: any): y is string { return true; }")]
    [InlineData("type Item = { name: string }; const k: keyof Item = \"nope\";")]
    [InlineData("class Hero { public health = 10; private secret = 1; } const k: keyof Hero = \"secret\";")]
    public void PredicatesAndKeyofAreChecked(string body) => Assert.Throws<ASLCompileException>(() => Run(body));

    [Theory]
    [InlineData("const t: [int, string] = [1, 2];")]
    [InlineData("const t: [int, string] = [1];")]
    [InlineData("const t: [int, string] = [1, \"a\"]; return t[2];")]
    [InlineData("const xs = [1, 2]; const t: [int, int] = xs;")]
    public void TuplesAreCheckedItemByItem(string body) => Assert.Throws<ASLCompileException>(() => Run(body));

    [Theory]
    [InlineData("function sum(...xs: int[]): int { let t = 0; foreach (const x in xs) { t += x; } return t; } const xs = [1, 2, 3]; return $\"{sum(...xs)} {sum(0, ...xs, 100)} {sum(...new int[0])}\";", "6 106 0")]
    [InlineData("import { List } from System.Collections; function sum(...xs: int[]): int { let t = 0; foreach (const x in xs) { t += x; } return t; } const l = new List<int>(); l.add(4); l.add(5); return $\"{sum(1, ...l)}\";", "10")]
    [InlineData("function pair(a: int, b: string): string { return $\"{b}{a}\"; } const t: [int, string] = [7, \"q\"]; return pair(...t);", "q7")]
    [InlineData("const f: any = (a: any, b: any, c: any) => $\"{a}-{b}-{c}\"; const rest: any = [4, 5]; return f(1, ...rest);", "1-4-5")]
    [InlineData("const xs = [5, 2, 8]; return $\"{Math.max(...xs)} {Math.min(...xs)} {Math.max(3, 9, 4)} {Math.max(1.5, 2.5)}\";", "8 2 9 2.5")]
    public void SpreadArgumentsGoInItemByItem(string body, string expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("function pair(a: int, b: string): string { return b; } const xs = [1, 2]; pair(...xs);")]
    [InlineData("function sum(...xs: int[]): int { return xs.length; } const names = [\"a\"]; sum(...names);")]
    public void SpreadArgumentsAreChecked(string body) => Assert.Throws<ASLCompileException>(() => Run(body));

    [Theory]
    [InlineData("const p: Pet = null; return p?.name ?? \"none\";", "none")]
    [InlineData("const p = new Pet(\"rex\", 3); return p?.name ?? \"none\";", "rex")]
    [InlineData("const p = new Pet(\"rex\", 3); return p.friend?.friend?.name ?? \"alone\";", "alone")]
    [InlineData("const p = new Pet(\"rex\", 3); p.friend = new Pet(\"tom\", 9); return p?.friend?.name;", "tom")]
    [InlineData("const p: Pet = null; const age: int? = p?.age; return age == null ? \"no age\" : \"age\";", "no age")]
    [InlineData("const p = new Pet(\"rex\", 3); return (p?.age ?? -1) + 1;", 4)]
    [InlineData("const p: Pet = null; return p?.hi() ?? \"silent\";", "silent")]
    [InlineData("const p: Pet = null; return p?.name.length ?? -1;", -1)]
    public void NullConditionalSkipsTheRestWhenNull(string body, object expected) => Assert.Equal(expected, Run(body));

    [Fact]
    public void NullConditionalEvaluatesItsTargetOnce()
    {
        const string Body = """
            let made: int = 0;
            function make(): Pet { made = made + 1; return new Pet("x", 1); }
            let name: string = make()?.name;
            return made;
            """;
        Assert.Equal(1, Run(Body));
    }

    [Fact]
    public void NullConditionalCallForItsEffectOnly()
    {
        const string Body = """
            let seen: List<int> = null;
            seen?.add(1);
            seen = new List<int>();
            seen?.add(2);
            return seen.count();
            """;
        Assert.Equal(1, Run(Body));
    }

    [Theory]
    [InlineData("const xs = new List<int>(); xs.add(5); xs.add(1); xs.add(3); xs.sort((a, b) => a - b); return $\"{xs[0]}{xs[1]}{xs[2]}\";", "135")]
    [InlineData("const xs = new List<int>(); xs.add(5); xs.add(1); xs.sort((a: int, b: int) => b - a); return xs[0];", 5)]
    [InlineData("const twice: Func<int, int> = x => x * 2; return twice(21);", 42)]
    [InlineData("const add: Func<int, int, int> = (a, b) => { const s = a + b; return s; }; return add(2, 3);", 5)]
    [InlineData("let total = 0; const add: Action<int> = x => total = total + x; add(4); add(6); return total;", 10)]
    [InlineData("let log = \"\"; const hello: Action = () => log = log + \"hi\"; hello(); hello(); return log;", "hihi")]
    [InlineData("let f = (x: int) => x * 3; return f(4);", 12)]
    [InlineData("const ns = new List<string>(); ns.add(\"bo\"); ns.add(\"alexandra\"); return ns.findIndex(n => n.length > 5);", 1)]
    [InlineData("const k = 10; const adder: Func<int, Func<int, int>> = a => b => a + b + k; return adder(1)(2);", 13)]
    public void ArrowFunctionsTakeTheirTypesFromTheDelegate(string body, object expected) => Assert.Equal(expected, Run(body));

    [Theory]
    [InlineData("let f = x => x;\nreturn 0;", "cannot tell this function's type")]
    [InlineData("const n = 3;\nconst s = n?.toString();\nreturn 0;", "'?.' needs something that can be null")]
    [InlineData("const s = $\"a {} b\";\nreturn s;", "empty '{}'")]
    [InlineData("const f: Func<int, int> = (a, b) => a;\nreturn 0;", "takes 1 parameter")]
    [InlineData("const s = $\"open {1 + 2\";\nreturn s;", "error")]
    public void MisusesAreExplained(string body, string message)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(() => Run(body));
        Assert.Contains(message, failed.Message, StringComparison.Ordinal);
    }
}
