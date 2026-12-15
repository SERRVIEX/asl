namespace ASL.Tests.Language;

using ASL.Semantics;

/// <summary>Reflection and attributes, as C# has them: a type's fields, properties and methods (names, types, static
/// or not), values read and written through them (instance and static, a wrong type refused), methods invoked by name,
/// attributes read back at run time from types and members (positional and named arguments), base types,
/// interfaces, kinds and assignability, the same asked of a value held as `any`; and what the compiler says of an
/// attribute: unknown, given a value that is not a constant or of the wrong type, and a use of something
/// `@Obsolete`. Each case returns what it computed; it has to be exactly this.</summary>
public class ReflectionTests
{
    private const string Prelude = """
        import { Attribute, FieldInfo, PropertyInfo, MethodInfo, Types, Exception } from System;
        import { List } from System.Collections;

        class Tag extends Attribute
        {
            public name: string;
            public weight = 1;
            public Tag(name: string) { self.name = name; }
        }

        """;

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(Prelude + source, new ASLOptions { FileName = name + ".asl" });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("@NoSuchThing class A { }", "ASL319")]
    [InlineData("class Plain { } @Plain class A { }", "ASL319")]
    [InlineData("@Tag(42) class A { }", "ASL429")]
    [InlineData("const n = \"x\"; @Tag(n) class A { }", "ASL453")]
    [InlineData("@Tag(\"a\", weight: \"heavy\") class A { }", "ASL453")]
    [InlineData("class A { public function f(@NoSuchThing x: int) { } }", "ASL319")]
    [InlineData("class A { public function f(@Tag(42) x: int) { } }", "ASL429")]
    [InlineData("class A { public function f(x: int) { } public function f(@Tag(1) x: string) { } }", "ASL429")]
    [InlineData("class A { public A(@NoSuchThing x: int) { } }", "ASL319")]
    [InlineData("function run() { const f = (@NoSuchThing x: int) => x; }", "ASL319")]
    [InlineData("enum Kind { @NoSuchThing Small, Big }", "ASL319")]
    [InlineData("enum Kind { Small, @Tag(42) Big }", "ASL429")]
    public void AttributesAreCheckedLikeCalls(string declarations, string code)
    {
        Assert.Contains(Diagnose(declarations), d => d.Severity >= Severity.Error && d.Format().Contains(code, StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("@Tag(\"a\") class A { }")]
    [InlineData("@Tag(\"a\", weight: 2) class A { }")]
    [InlineData("enum Kind { Small, Big } class Size extends Attribute { public kind: Kind; public Size(kind: Kind) { self.kind = kind; } } @Size(Kind.Big) class A { }")]
    [InlineData("@Obsolete(\"use B\") class A { public static function f() { } } @Obsolete(\"gone\") class B { public static function g() { A.f(); } }")]
    public void ConstantArgumentsAreAccepted(string declarations)
    {
        Assert.DoesNotContain(Diagnose(declarations), d => d.Severity >= Severity.Error || d.Format().Contains("ASL813", StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("class A { @Obsolete(\"use g\") public static function f() { } public static function g() { } } function run() { A.f(); } run();", "'f' is obsolete: use g")]
    [InlineData("class A { @Obsolete(\"use other\") public static n = 1; } function run(): int { return A.n; } run();", "'n' is obsolete: use other")]
    [InlineData("@Obsolete(\"use B\") class A { } function run() { const a = new A(); } run();", "'A' is obsolete: use B")]
    public void UsingSomethingObsoleteWarns(string declarations, string message)
    {
        Diagnostic warning = Assert.Single(Diagnose(declarations), d => d.Format().Contains("ASL813", StringComparison.Ordinal));
        Assert.Equal(Severity.Warning, warning.Severity);
        Assert.Contains(message, warning.Format(), StringComparison.Ordinal);
    }

    // What compiling the declarations says: its errors when it does not compile, its warnings when it does
    private static IReadOnlyList<Diagnostic> Diagnose(string declarations)
    {
        try
        {
            using ASLScript script = ASLScript.Forge(Prelude + declarations + "\nreturn 0;", new ASLOptions { FileName = "attributes.asl" });
            return script.Warnings;
        }
        catch (ASLCompileException failed)
        {
            return failed.Errors;
        }
    }

    internal static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["r01_fields"] = ("x:int y:int label:string count:int | 3 | 7 9 | true false", """
            class Point { public x: int; public y: int; public label = "p"; public static count = 3; private secret = 0; }
            let names = "";
            foreach (const field in typeof(Point).getFields()) { names = names + (names == "" ? "" : " ") + field.name + ":" + field.fieldType.name; }
            const point = new Point();
            const x = typeof(Point).getField("x")!;
            x.setValue(point, 7);
            typeof(Point).getField("y")!.setValue(point, 9);
            const count = typeof(Point).getField("count")!;
            return $"{names} | {count.getValue(null)} | {x.getValue(point)} {point.y} | {count.isStatic} {x.isStatic}";
            """),

        ["r02_static_fields_written"] = ("3 10 10", """
            class Counter { public static count = 3; }
            const field = Types.getField(typeof(Counter), "count")!;
            const before = field.getValue(null);
            field.setValue(null, 10);
            return $"{before} {Counter.count} {field.getValue(null)}";
            """),

        ["r03_properties"] = ("age:int:true:true name:string:true:false | 5 6 | Ana | 2", """
            class Person
            {
                private _age = 5;
                public age: int { get { return self._age; } set { self._age = value; } }
                public name: string { get { return "Ana"; } }
                public static made: int { get; set; }
            }
            let shown = "";
            foreach (const p in typeof(Person).getProperties())
            {
                if (!p.isStatic) { shown = shown + (shown == "" ? "" : " ") + p.name + ":" + p.propertyType.name + ":" + p.canRead + ":" + p.canWrite; }
            }
            const person = new Person();
            const age = typeof(Person).getProperty("age")!;
            const before = age.getValue(person);
            age.setValue(person, 6);
            typeof(Person).getProperty("made")!.setValue(null, 2);
            const name = typeof(Person).getProperty("name")!.getValue(person);
            return $"{shown} | {before} {person.age} | {name} | {Person.made}";
            """),

        ["r04_methods_and_invoke"] = ("int add(a, b) | int,int | 5 | hi Bo | 12", """
            class Calc
            {
                public function add(a: int, b: int): int { return a + b; }
                public function greet(name: string): string { return "hi " + name; }
                public static function twice(n: int): int { return n * 2; }
            }
            const add = typeof(Calc).getMethod("add")!;
            let types = "";
            foreach (const t in add.parameterTypes) { types = types + (types == "" ? "" : ",") + t.name; }
            const calc = new Calc();
            const sum = add.invoke(calc, 2, 3);
            const greeting = typeof(Calc).getMethod("greet")!.invoke(calc, "Bo");
            const twice = typeof(Calc).getMethod("twice")!;
            return $"{add} | {types} | {sum} | {greeting} | {twice.invoke(null, 6)}";
            """),

        ["r05_attributes_on_types_and_members"] = ("mob 1 | fast 3 | true false | 1 0", """
            @Tag("mob")
            class Mob
            {
                @Tag("fast", weight: 3) public speed = 2;
                @Tag("act") public function act() { }
                public plain = 0;
            }
            const onType = typeof(Mob).getAttribute<Tag>()!;
            const onField = typeof(Mob).getField("speed")!.getAttribute<Tag>()!;
            const hasTag = typeof(Mob).hasAttribute<Tag>();
            const hasObsolete = Types.hasAttribute<Obsolete>(typeof(Mob));
            const onMethod = typeof(Mob).getMethod("act")!.getAttributes().length;
            const onPlain = typeof(Mob).getField("plain")!.getAttributes().length;
            return $"{onType.name} {onType.weight} | {onField.name} {onField.weight} | {hasTag} {hasObsolete} | {onMethod} {onPlain}";
            """),

        ["r06_types_and_kinds"] = ("Animal | INamed | true false false false | false true true true | true false | true true true true false | true", """
            interface INamed { function name(): string; }
            class Animal { }
            class Dog extends Animal implements INamed { public function name(): string { return "dog"; } }
            struct Spot { public x: int; }
            enum Kind { A, B }
            const dog = typeof(Dog);
            let faces = "";
            foreach (const face in dog.getInterfaces()) { faces = faces + face.name; }
            const ints = typeof(int[]);
            return $"{dog.getBaseType()!.name} | {faces} | {dog.isClass} {dog.isStruct} {dog.isInterface} {dog.isEnum} | {typeof(Spot).isClass} {typeof(Spot).isStruct} {typeof(Kind).isEnum} {typeof(INamed).isInterface} | {typeof(Animal).isAssignableFrom(dog)} {dog.isAssignableFrom(typeof(Animal))} | {typeof(int).isPrimitive} {typeof(int).isValueType} {typeof(Spot).isValueType} {ints.isArray} {dog.isValueType} | {typeof(List<int>).isGeneric}";
            """),

        ["r07_reflection_on_any"] = ("Bag 2 | items count | 4", """
            class Bag { public items = 2; public count = 4; }
            const held: any = new Bag();
            const type = held.getType();
            let names = "";
            const fields: FieldInfo[] = type.getFields();
            foreach (const field in fields) { names = names + (names == "" ? "" : " ") + field.name; }
            const items = type.getField("items")!.getValue(held);
            const count = type.getField("count")!.getValue(held);
            return $"{type.name} {items} | {names} | {count}";
            """),

        ["r08_wrong_values_refused"] = ("refused: 'x' is a 'int' and cannot hold a string | 1", """
            class Point { public x = 1; }
            const point = new Point();
            let said = "";
            try { typeof(Point).getField("x")!.setValue(point, "seven"); }
            catch (Exception e) { said = "refused: " + e.message(); }
            return $"{said} | {point.x}";
            """),

        ["r10_classes_found_and_made"] = ("Hello,Greet, | hello ana3 you1 | 'Base' cannot be made by reflection: it is abstract, static or generic, or has no public constructor | no public constructor of 'Greet' takes 1 | 'Other' is not a 'IPlugin'", """
            interface IPlugin { function start(): string; }
            abstract class Base implements IPlugin { public abstract function start(): string; }
            class Hello extends Base { public override function start(): string { return "hello"; } }
            class Greet implements IPlugin
            {
                private who: string;
                private times: int;
                public Greet() { self.who = "you"; self.times = 1; }
                public Greet(who: string, times: int) { self.who = who; self.times = times; }
                public function start(): string { return self.who + self.times; }
            }
            class Other { }
            let names = "";
            foreach (const t in typeof(IPlugin).getImplementations()) { names = names + t.name + ","; }
            const hello = Types.createInstance<IPlugin>(typeof(Hello));
            const greet = typeof(Greet).createInstance<IPlugin>("ana", 3);
            const plain = Types.createInstance<Greet>(typeof(Greet));
            let abstractOne = "";
            try { Types.createInstance<IPlugin>(typeof(Base)); } catch (Exception e) { abstractOne = e.message(); }
            let wrongCount = "";
            try { Types.createInstance<Greet>(typeof(Greet), 1); } catch (Exception e) { wrongCount = e.message(); }
            let wrongType = "";
            try { Types.createInstance<IPlugin>(typeof(Other)); } catch (Exception e) { wrongType = e.message(); }
            return $"{names} | {hello.start()} {greet.start()} {plain.start()} | {abstractOne} | {wrongCount} | {wrongType}";
            """),

        ["r11_classes_listed"] = ("true true false false", """
            class A { }
            abstract class B { }
            class C<T> { }
            let a = false; let b = false; let c = false; let tag = false;
            foreach (const t in Types.getClasses())
            {
                if (t == typeof(A)) { a = true; }
                if (t == typeof(B)) { b = true; }
                if (t.name == "C") { c = true; }
                if (t == typeof(Tag)) { tag = true; }
            }
            return $"{a} {tag} {b} {c}";
            """),

        ["r12_parameter_attributes"] = ("hp 3 | 0 | 1 | none", """
            class Mob
            {
                public function heal(@Tag("hp", weight: 3) amount: int, @Tag("who") @Tag("twice") from: string, plain: int): void { }
            }
            const heal = typeof(Mob).getMethod("heal")!;
            const first = heal.getParameterAttribute<Tag>(0)!;
            const none = heal.getParameterAttribute<Tag>(2);
            const last = none == null ? "none" : none.name;
            return $"{first.name} {first.weight} | {heal.getParameterAttributes(2).length} | {heal.getParameterAttributes(1).length - 1} | {last}";
            """),

        ["r09_casts_before_typeof_and_interpolations"] = ("int | 3", """
            const type = (Type)typeof(int);
            const text = (string)$"{1 + 2}";
            return $"{type.name} | {text}";
            """),
    };
}
