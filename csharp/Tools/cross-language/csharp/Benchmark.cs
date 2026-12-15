namespace CrossLanguage;

internal static class Benchmark
{
    private interface IShape { int Area(); }
    private abstract class Node(int id)
    {
        protected int id = id;
        public abstract int Weight();
        public virtual int Adjusted() => Weight() + 1;
    }
    private class Leaf : Node
    {
        public Leaf(int id) : base(id) { }
        public override int Weight() => id * 2;
    }
    private class Branch : Node, IShape
    {
        private int span;
        public Branch(int id, int span) : base(id) { this.span = span; }
        public override int Weight() => id + span;
        public override int Adjusted() => base.Adjusted() * 2;
        public int Area() => span * span;
    }
    private class Box<T>(T value)
    {
        private T value = value;
        public T Get() => value;
        public void Set(T value) { this.value = value; }
    }
    private class Pair<A, B>(A first, B second)
    {
        public A First = first;
        public B Second = second;
    }
    private static class Util
    {
        public static T Identity<T>(T value) => value;
        public static int Count<T>(T[] items) => items.Length;
    }
    private struct Vec
    {
        public int x, y;
        public int Dot(Vec other) => x * other.x + y * other.y;
    }
    private delegate int Transform(int value);
    private static int Weighted(int baseValue, int scale = 2, int offset = 0) => baseValue * scale + offset;
    public static string Run()
    {
        string text = "";
        int generics = 0;
        var bi = new Box<int>(0);
        var bv = new Box<Vec>(new Vec());
        for (int i = 0; i < 300000; i++)
        {
            bi.Set(i);
            generics += bi.Get();
            generics += Util.Identity<int>(i);
        }
        var p = new Pair<int, string>(3, "three");
        generics += p.First;
        text += "generics=" + generics + "\n";

        var nodes = new Node[64];
        for (int i = 0; i < 64; i++)
        {
            if (i % 2 == 0) nodes[i] = new Leaf(i);
            else nodes[i] = new Branch(i, i + 3);
        }
        int virt = 0;
        for (int round = 0; round < 8000; round++)
            foreach (Node n in nodes) virt += n.Adjusted();
        text += "virtual=" + virt + "\n";

        var shapes = new IShape[32];
        for (int i = 0; i < 32; i++) shapes[i] = new Branch(i, i + 1);
        int iface = 0;
        for (int round = 0; round < 16000; round++)
            foreach (IShape s in shapes) iface += s.Area();
        text += "interface=" + iface + "\n";

        var a = new Vec { x = 3, y = 4 };
        var b = new Vec { x = 5, y = 6 };
        int dots = 0;
        for (int i = 0; i < 1000000; i++) { a.x = i; dots += a.Dot(b); }
        text += "structs=" + dots + "\n";

        // A captured local (not a C# const) keeps the delegate a closure, as in the ASL source.
        int factor = 3;
        Transform scaled = value => value * factor;
        int viaDelegate = 0;
        for (int i = 0; i < 500000; i++) viaDelegate += scaled(i);
        text += "delegates=" + viaDelegate + "\n";

        int named = 0;
        for (int i = 0; i < 300000; i++)
        {
            named += Weighted(i);
            named += Weighted(i, scale: 3);
            named += Weighted(i, offset: 1, scale: 4);
        }
        text += "named=" + named + "\n";

        int allocated = 0;
        for (int i = 0; i < 200000; i++)
        {
            var leaf = new Leaf(i);
            allocated += leaf.Weight();
        }
        text += "allocated=" + allocated + "\n";

        int strings = 0;
        for (int i = 0; i < 40000; i++) { string s = "n" + i; strings += s.Length; }
        text += "strings=" + strings + "\n";
        var numbers = new int[1024];
        return text + "arrays=" + Util.Count(numbers) + "," + bv.Get().x;
    }
}
