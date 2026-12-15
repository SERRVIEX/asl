namespace ASL.Tests.Language;

using ASL.Semantics;

/// <summary>Programs of several files: modules with functions and fields of their own (public, private to the module's
/// files, internal to its family), fields set in order when the module loads, state a module keeps, types from a module,
/// a class's statics imported bare, names written in full with no import, and every import that cannot be. Each case
/// returns what it computed; it has to be exactly this.</summary>
public class ModuleTests
{
    // The modules every case may use
    private const string Shop = """
        module Game.Shop
        {
            import { List } from System.Collections;

            public tax = 5;
            public type Money = double;
            const prices = numbers(3);
            internal function mark(): string { return "!"; }
            internal const discount = 2;

            public function price(item: int): int { return prices[item] + tax; }
            public function reveal(): int { return extra(); }
            function numbers(n: int): List<int> { const made = new List<int>(n); for (let i = 0; i < n; i++) { made.add(i * 10); } return made; }
        }
        """;

    // More of Game.Shop, in a file of its own: what is private to the module is every file's
    private const string ShopMore = """
        module Game.Shop
        {
            const secret = 41;
            function extra(): int { return secret + 1; }
        }
        """;

    private const string Ui = """
        module Game.Ui
        {
            import { mark } from Game.Shop;

            public function title(text: string): string { return text + mark(); }
        }
        """;

    private const string Order = """
        module Load.Order
        {
            public a = 1;
            public b = a + 1;
            public c = twice(b);
            public early = late + 1;
            public late = 5;
            function twice(x: int): int { return x * 2; }
        }
        """;

    private const string Counter = """
        module Game.Counter
        {
            let count = 0;
            public function bump(): int { count++; return count; }
            public function current(): int { return count; }
        }
        """;

    private const string Bumper = """
        module Game.Bumper
        {
            import { bump } from Game.Counter;

            public function twice(): int { bump(); return bump(); }
        }
        """;

    private const string Model = """
        module Game.Model
        {
            public class Item
            {
                public name: string;
                public Item(name: string) { self.name = name; }
            }

            public type Card = { title: string, price?: int };
            public enum Rarity { Common, Rare }
            public enum Weather { Sun = "sun", Rain = "rain" }
            public type Day = { name: string, weather: Weather };
            public static class Tools
            {
                public static function shout(text: string): string { return text.toUpper(); }
                public static level = 3;
            }
        }
        """;

    private const string Bank = """
        module Game.Bank
        {
            public tax = 9;
        }
        """;

    private const string Other = """
        module Other.Place
        {
            import { mark } from Game.Shop;

            public function marked(): string { return mark(); }
        }
        """;

    private static readonly SourceFile[] Modules =
    [
        new("shop.asl", Shop), new("shop-more.asl", ShopMore), new("ui.asl", Ui), new("order.asl", Order),
        new("counter.asl", Counter), new("bumper.asl", Bumper), new("model.asl", Model), new("bank.asl", Bank),
    ];

    public static TheoryData<string> Names => new([.. Cases.Keys]);

    [Theory]
    [MemberData(nameof(Names))]
    public void EachCaseGivesItsAnswer(string name)
    {
        (string expected, string source) = Cases[name];
        using ASLScript script = ASLScript.Forge(source, new ASLOptions { FileName = name + ".asl", Sources = Modules });
        Assert.Equal(expected, script.RunUntilSettled(script.Run())?.ToString());
    }

    [Theory]
    [InlineData("import { secret } from Game.Shop; return 0;", "secret")]
    [InlineData("import { nothing } from Game.Shop; return 0;", "nothing")]
    [InlineData("import { List } from No.Such.Module; return 0;", "No.Such.Module")]
    [InlineData("return Game.Shop.numbers(3).count();", "numbers")]
    [InlineData("return \"\" + Game.Shop.secret;", "secret")]
    [InlineData("import { discount } from Game.Shop; return \"\" + discount;", "discount")]
    [InlineData("import { tax } from Game.Shop; import { tax } from Game.Bank; return \"\" + tax;", "tax")]
    public void AnImportThatCannotBeSaysWhich(string main, string named)
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(
            () => ASLScript.Compile(main, new ASLOptions { FileName = "main.asl", Sources = Modules }));
        string first = failed.Message.Split('\n').First(line => line.Contains("error ASL", StringComparison.Ordinal));
        Assert.Contains("main.asl", first, StringComparison.Ordinal);
        Assert.Contains(named, first, StringComparison.Ordinal);
    }

    [Fact]
    public void InternalReachesTheFamilyAndNoFurther()
    {
        ASLCompileException failed = Assert.Throws<ASLCompileException>(
            () => ASLScript.Compile("return 0;", new ASLOptions { FileName = "main.asl", Sources = [.. Modules, new SourceFile("other.asl", Other)] }));
        string[] errors = [.. failed.Message.Split('\n').Where(line => line.Contains("error ASL", StringComparison.Ordinal))];
        Assert.Single(errors);
        Assert.Contains("'mark' is internal", errors[0], StringComparison.Ordinal);
        Assert.Contains("other.asl(5,", errors[0], StringComparison.Ordinal);
    }

    private static readonly Dictionary<string, (string Expected, string Source)> Cases = new()
    {
        ["string_enums_from_a_module"] = ("true rain 2 sun", """
            import { Weather, Day } from Game.Model;
            const day: Day = JSON.parse("{\"name\":\"mon\",\"weather\":\"rain\"}");
            const all: Weather[] = [Weather.Sun, Weather.Rain];
            const w: Weather = "sun";
            return $"{day.weather == Weather.Rain} {day.weather} {all.length} {w}";
            """),
        ["m01_functions_and_fields"] = ("25 5 15", """
            import { price, tax } from Game.Shop;
            return price(2) + " " + tax + " " + Game.Shop.price(1);
            """),
        ["m02_private_is_every_file_of_the_module"] = ("42", """
            import { reveal } from Game.Shop;
            return "" + reveal();
            """),
        ["m03_internal_is_the_family"] = ("Shop!", """
            import { title } from Game.Ui;
            return title("Shop");
            """),
        ["m04_fields_are_set_in_order"] = ("1 2 4 1 5", """
            import { a, b, c, early, late } from Load.Order;
            return a + " " + b + " " + c + " " + early + " " + late;
            """),
        ["m05_a_module_keeps_its_state"] = ("1 3 3", """
            import { bump, current } from Game.Counter;
            import { twice } from Game.Bumper;
            const first = bump();
            const after = twice();
            return first + " " + after + " " + current();
            """),
        ["m06_types_from_a_module"] = ("x t Rare HEY 3", """
            import { Item, Card, Rarity, Tools } from Game.Model;
            const item = new Item("x");
            const card: Card = { title: "t" };
            return item.name + " " + card.title + " " + Rarity.Rare + " " + Tools.shout("hey") + " " + Tools.level;
            """),
        ["m07_a_classes_statics_bare"] = ("3 3.14 HEY 3", """
            import { clamp, PI } from System.Math;
            import { shout, level } from Game.Model.Tools;
            import { Numbers } from System.Text;
            return clamp(5, 0, 3) + " " + Numbers.fixed(PI(), 2) + " " + shout("hey") + " " + level;
            """),
        ["m08_written_in_full_with_no_import"] = ("5 3 x HEY", """
            const item = new Game.Model.Item("x");
            return Game.Shop.price(0) + " " + System.Math.abs(-3) + " " + item.name + " " + Game.Model.Tools.shout("hey");
            """),
        ["m09_a_field_written_through_its_module"] = ("6 6", """
            import { tax } from Game.Shop;
            Game.Shop.tax = 6;
            return Game.Shop.tax + " " + Game.Shop.price(0) / 1;
            """),
        ["m10_type_names_any_type"] = ("1970 1.5 2", """
            import { List } from System.Collections;
            type Clock = System.DateTime;                // static members reached through it
            type Number = double;
            type Names = List<string>;
            function half(n: Number): Number { return n / 2; }
            const names: Names = new Names();
            names.add("a");
            names.add("b");
            return $"{Clock.fromUnixMilliseconds(0).year()} {half(3)} {names.count()}";
            """),
        ["m11_a_public_type_reaches_every_file"] = ("2.5", """
            import { Money } from Game.Shop;
            const m: Money = 2.5;
            return $"{m}";
            """),
    };
}
