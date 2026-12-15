module Example
{
    // Interfaces that extend interfaces, abstract classes that leave work for a class three levels down,
    // and a generic interface a class closes over itself.
    public interface IReadable
    {
        function read(): string;
    }

    // An interface extends another. A class implementing this one owes both.
    public interface IStored extends IReadable
    {
        function size(): int;
    }

    // A generic interface. `T` is the implementation's own type, which it names in its own implements
    // clause - the class is not defined yet at that point, and does not need to be.
    public interface ICopyable<T>
    {
        function copy(): T;
    }

    public abstract class Resource implements IStored
    {
        protected name: string;
        public Resource(name: string) { self.name = name; }

        // Left open here and NOT implemented by the next class down - Asset stays abstract too, and the
        // leaf answers both.
        public abstract function read(): string;
        public abstract function size(): int;

        // A virtual with a body: overridable, but not required.
        public virtual function label(): string { return "resource:" + self.name; }
    }

    public abstract class Asset extends Resource
    {
        public Asset(name: string) { super(name); }
        // Answers one of the two. `size` is still open, so this class is still abstract.
        public override function read(): string { return "asset<" + self.name + ">"; }
        // An override keeps the access it was given: `label` is public in Resource and public here.
        public override function label(): string { return "asset:" + self.name; }
    }

    public class Texture extends Asset implements ICopyable<Texture>
    {
        private pixels: int;
        public Texture(name: string, pixels: int) { super(name); self.pixels = pixels; }
        public override function size(): int { return self.pixels * 4; }
        public function copy(): Texture { return new Texture(self.name, self.pixels); }
    }

    public class Note extends Resource implements ICopyable<Note>
    {
        private text: string;
        public Note(name: string, text: string) { super(name); self.text = text; }
        public override function read(): string { return self.text; }
        public override function size(): int { return self.text.length; }
        public function copy(): Note { return new Note(self.name, self.text); }
    }

    // Implements nothing, so an `as` against it fails and yields null.
    public class Plain { }

    public class Program
    {
        // Taken as the derived interface, used through the one it extends.
        public static function describe(stored: IStored): string { return stored.read() + "/" + stored.size(); }

        public static function run(): string
        {
            let text = "";

            const t = new Texture("wall", 64);
            const n = new Note("todo", "buy milk");

            // Abstract implemented across three levels: `read` at Asset, `size` at Texture.
            text = text + "levels=" + t.read() + "," + t.size() + "\n";
            text = text + "virtual=" + t.label() + "," + n.label() + "\n";

            // Through the extending interface, which carries the extended one's member too.
            text = text + "iface=" + describe(t) + ";" + describe(n) + "\n";

            // And through the interface it extends, reached from a value typed as the derived one.
            const stored: IStored = t;
            const readable: IReadable = stored;
            text = text + "extends=" + readable.read() + "\n";

            // The self-referencing generic: `copy` returns the implementation's own type, not the
            // interface, so no cast is needed to reach what Texture adds.
            const copyable: ICopyable<Texture> = t;
            const copied = copyable.copy();
            text = text + "self-generic=" + copied.size() + "\n";

            // A cast to an interface, then a call through it, in one expression.
            text = text + "as=" + (n as IReadable).read() + "\n";
            text = text + "cast=" + ((IStored)n).size() + "\n";

            // A failed `as` gives null rather than throwing. The test is for a non-generic interface:
            // `n as ICopyable<Texture>` does not compile, because an object knows it was made from
            // `ICopyable` and not which argument closed it - types are not monomorphised, only methods.
            const notStored = new Plain() as IReadable;
            text = text + "failed-as=" + (notStored == null) + "\n";

            // An array of the base type, holding both leaves, dispatched virtually.
            const all = new Resource[2];
            all[0] = t; all[1] = n;
            let total = 0;
            foreach (const each in all) { total = total + each.size(); }
            text = text + "total=" + total;
            return text;
        }
    }
}
