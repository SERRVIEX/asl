#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace ASL.Forge;

using ASL.Bytecode;
using static ASL.Forge.ForgeData;

/// <summary>
/// <c>XML</c> and <c>XmlElement</c>: <c>XML.parse(text)</c> reads a document into elements, each its name, its
/// attributes in their order, its child elements and its own text (entities read, CDATA kept; in an element that holds
/// elements too, each run of text is trimmed and the runs are joined by a space). The declaration, comments, processing
/// instructions and the DOCTYPE are passed over. <c>XML.stringify(element, indent)</c> writes one back.
/// </summary>
internal static unsafe class ForgeXML
{
    private const string ElementClass = "System.XmlElement";

    // XmlElement's fields
    private const string Tag = "tag";
    private const string Names = "names";
    private const string Values = "values";
    private const string Attributes = "attributeCount";
    private const string Items = "items";
    private const string Size = "size";
    private const string Content = "content";

    // ---- XML -----------------------------------------------------------------------------------

    // XML.parse: A the root element, B the text
    public static ForgeInstruction* Parse(ForgeInstruction* ip, ulong* f)
    {
        var text = (ulong*)f[ip->B];
        if (text == null) return NoObject(ip, f, "the text");
        Read root;
        try
        {
            root = new Reader(ForgeStrings.Span(text).ToString()).Document();
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        return Answer(ip, f, (ulong)Make(f, root, ShapeOf(f, ElementClass)));
    }

    // XML.stringify: A the XML, B the element, C the indent
    public static ForgeInstruction* Stringify(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        var text = new StringBuilder();
        try
        {
            Write(text, element, ShapeOf(f, ElementClass), Text((ulong*)f[ip->C]) ?? "", 0);
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        return Answer(ip, f, text.ToString());
    }

    // XML.escape: A the text escaped, B the text
    public static ForgeInstruction* Escape(ForgeInstruction* ip, ulong* f)
    {
        var text = (ulong*)f[ip->B];
        var made = new StringBuilder();
        if (text != null) Escaped(made, ForgeStrings.Span(text));
        return Answer(ip, f, made.ToString());
    }

    // ---- XmlElement: B the element -------------------------------------------------------------

    // childAt(index): C the index
    public static ForgeInstruction* ChildAt(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        Shape shape = ShapeOf(f, ElementClass);
        int index = (int)f[ip->C], count = (int)element[shape[Size]];
        if (index < 0 || index >= count)
        {
            return ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", $"<{Text((ulong*)element[shape[Tag]])}> has no child [{index}] (it has {count})");
        }

        return Answer(ip, f, Item((ulong*)element[shape[Items]], index));
    }

    // attribute(name): A its value, null when it has none; C the name
    public static ForgeInstruction* Attribute(ForgeInstruction* ip, ulong* f)
    {
        if (!Named(ip, f, out ulong* element, out string name, out Shape shape, out ForgeInstruction* fault)) return fault;
        int index = AttributeIndex(element, shape, name);
        return Answer(ip, f, index < 0 ? 0 : Item((ulong*)element[shape[Values]], index));
    }

    // the indexer's set: C the name, D the value (a string; null takes it away)
    public static ForgeInstruction* SetAttribute(ForgeInstruction* ip, ulong* f)
    {
        if (!Named(ip, f, out ulong* element, out string name, out Shape shape, out ForgeInstruction* fault)) return fault;
        var value = (ulong*)f[ip->D];
        if (value == null) TakeAttribute(element, shape, AttributeIndex(element, shape, name));
        else PutAttribute(f, element, shape, name, value);
        return ip + 1;
    }

    // set(name, value): A the element, C the name, D the value (a string, a number or a bool, written as text)
    public static ForgeInstruction* Set(ForgeInstruction* ip, ulong* f)
    {
        if (!Named(ip, f, out ulong* element, out string name, out Shape shape, out ForgeInstruction* fault)) return fault;
        var value = (ulong*)f[ip->D];
        if (value == null) return NoObject(ip, f, "the value");
        if (!ForgeStrings.IsString(value))
        {
            if (Boxed(value) is BytecodeTypeKind.Void) return ForgeExceptions.Raise(ip, f, "System.ArgumentException", "an attribute is a string, a number or a bool");
            ForgeTemporaries.Hold(element);
            value = ForgeDynamic.TextOfBox(f, value);
            ForgeTemporaries.Release(1);
        }

        PutAttribute(f, element, shape, name, value);
        return Answer(ip, f, (ulong)element);
    }

    // removeAttribute(name): A whether it had it
    public static ForgeInstruction* RemoveAttribute(ForgeInstruction* ip, ulong* f)
    {
        if (!Named(ip, f, out ulong* element, out string name, out Shape shape, out ForgeInstruction* fault)) return fault;
        int index = AttributeIndex(element, shape, name);
        TakeAttribute(element, shape, index);
        return Answer(ip, f, index >= 0 ? 1UL : 0UL);
    }

    // attributes(): A its attributes' names, in order
    public static ForgeInstruction* AttributeNames(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        Shape shape = ShapeOf(f, ElementClass);
        int count = (int)element[shape[Attributes]];
        ulong* made = NewArray(f, shape, Names, count);
        var names = (ulong*)element[shape[Names]];
        for (int i = 0; i < count; i++) SetItem(made, i, Item(names, i));
        return Answer(ip, f, (ulong)made);
    }

    // children(name): A its children of that name ("*" all), C the name
    public static ForgeInstruction* Children(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        Shape shape = ShapeOf(f, ElementClass);
        var found = new List<ulong>();
        Named(element, shape, Text((ulong*)f[ip->C]) ?? "*", found);
        return Answer(ip, f, (ulong)Array(f, shape, found));
    }

    // find(path): A the first element down the path, null when there is none; C the path
    public static ForgeInstruction* Find(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        List<ulong> found = Down(element, ShapeOf(f, ElementClass), Text((ulong*)f[ip->C]));
        return Answer(ip, f, found.Count > 0 ? found[0] : 0);
    }

    // findAll(path): A every element down the path, in document order
    public static ForgeInstruction* FindAll(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        Shape shape = ShapeOf(f, ElementClass);
        return Answer(ip, f, (ulong)Array(f, shape, Down(element, shape, Text((ulong*)f[ip->C]))));
    }

    // add(child): A the element, C the child, put last
    public static ForgeInstruction* Add(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        var child = (ulong*)f[ip->C];
        if (element == null) return NoObject(ip, f, "the element");
        if (child == null) return NoObject(ip, f, "the child");
        Shape shape = ShapeOf(f, ElementClass);
        if (child == element || Within(child, element, shape, 0))
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", "an element cannot hold itself or one it is inside");
        }

        ForgeTemporaries.Hold(element);
        ForgeTemporaries.Hold(child);
        int count = (int)element[shape[Size]];
        SetItem(Room(f, element, shape, Items, Size), count, (ulong)child);
        SetInt(element, shape[Size], count + 1);
        ForgeTemporaries.Release(2);
        return Answer(ip, f, (ulong)element);
    }

    // remove(child): A whether it was one of its children, C the child
    public static ForgeInstruction* Remove(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        Shape shape = ShapeOf(f, ElementClass);
        int count = (int)element[shape[Size]];
        var items = (ulong*)element[shape[Items]];
        for (int i = 0; i < count; i++)
        {
            if (Item(items, i) != f[ip->C]) continue;
            Cut(element, shape, Items, Size, i);
            return Answer(ip, f, 1);
        }

        return Answer(ip, f, 0);
    }

    // innerText(): A all the text in it, its own then its children's, deep
    public static ForgeInstruction* InnerText(ForgeInstruction* ip, ulong* f)
    {
        var element = (ulong*)f[ip->B];
        if (element == null) return NoObject(ip, f, "the element");
        var text = new StringBuilder();
        Collect(element, ShapeOf(f, ElementClass), text, 0);
        return Answer(ip, f, text.ToString());
    }

    // ---- the objects -----------------------------------------------------------------------------

    // An element read made into an XmlElement
    private static ulong* Make(ulong* f, Read read, Shape shape)
    {
        ulong* element = shape.New(f);
        ForgeTemporaries.Hold(element);
        element[shape[Tag]] = (ulong)ForgeStrings.Make(f, read.Name);
        element[shape[Content]] = (ulong)ForgeStrings.Make(f, read.Text);
        element[shape[Names]] = (ulong)NewArray(f, shape, Names, read.Attributes.Count);
        element[shape[Values]] = (ulong)NewArray(f, shape, Values, read.Attributes.Count);
        for (int i = 0; i < read.Attributes.Count; i++)
        {
            SetItem((ulong*)element[shape[Names]], i, (ulong)ForgeStrings.Make(f, read.Attributes[i].Name));
            SetItem((ulong*)element[shape[Values]], i, (ulong)ForgeStrings.Make(f, read.Attributes[i].Value));
            SetInt(element, shape[Attributes], i + 1);
        }

        element[shape[Items]] = (ulong)NewArray(f, shape, Items, read.Children.Count);
        for (int i = 0; i < read.Children.Count; i++)
        {
            ulong* child = Make(f, read.Children[i], shape);
            SetItem((ulong*)element[shape[Items]], i, (ulong)child);
            SetInt(element, shape[Size], i + 1);
        }

        ForgeTemporaries.Release(1);
        return element;
    }

    private static bool Named(ForgeInstruction* ip, ulong* f, out ulong* element, out string name, out Shape shape, out ForgeInstruction* fault)
    {
        element = (ulong*)f[ip->B];
        name = Text((ulong*)f[ip->C]) ?? "";
        shape = ShapeOf(f, ElementClass);
        fault = element == null ? NoObject(ip, f, "the element") : f[ip->C] == 0 ? NoObject(ip, f, "the attribute's name") : null;
        return fault == null;
    }

    private static int AttributeIndex(ulong* element, Shape shape, string name)
    {
        int count = (int)element[shape[Attributes]];
        var names = (ulong*)element[shape[Names]];
        for (int i = 0; i < count; i++)
        {
            if (Same((ulong*)Item(names, i), name)) return i;
        }

        return -1;
    }

    // An attribute set: replaced where it has it, added last where not
    private static void PutAttribute(ulong* f, ulong* element, Shape shape, string name, ulong* value)
    {
        int index = AttributeIndex(element, shape, name);
        if (index >= 0)
        {
            SetItem((ulong*)element[shape[Values]], index, (ulong)value);
            return;
        }

        ForgeTemporaries.Hold(element);
        ForgeTemporaries.Hold(value);
        ulong* key = ForgeStrings.Make(f, name);
        ForgeTemporaries.Hold(key);
        int count = (int)element[shape[Attributes]];
        SetItem(Room(f, element, shape, Names, Attributes), count, (ulong)key);
        SetItem(Room(f, element, shape, Values, Attributes), count, (ulong)value);
        SetInt(element, shape[Attributes], count + 1);
        ForgeTemporaries.Release(3);
    }

    private static void TakeAttribute(ulong* element, Shape shape, int index)
    {
        if (index < 0) return;
        int count = (int)element[shape[Attributes]];
        Cut(element, shape, Names, Attributes, index);
        SetInt(element, shape[Attributes], count);
        Cut(element, shape, Values, Attributes, index);
    }

    // The children of an element that have a name ("*" any)
    private static void Named(ulong* element, Shape shape, string name, List<ulong> into)
    {
        int count = (int)element[shape[Size]];
        var items = (ulong*)element[shape[Items]];
        for (int i = 0; i < count; i++)
        {
            var child = (ulong*)Item(items, i);
            if (child != null && (name == "*" || Same((ulong*)child[shape[Tag]], name))) into.Add((ulong)child);
        }
    }

    // Down a path of names parted by '/'
    private static List<ulong> Down(ulong* element, Shape shape, string? path)
    {
        var at = new List<ulong> { (ulong)element };
        if (path is null) return at;
        foreach (string step in path.Split('/', StringSplitOptions.RemoveEmptyEntries))
        {
            var next = new List<ulong>();
            foreach (ulong from in at) Named((ulong*)from, shape, step, next);
            at = next;
        }

        return at;
    }

    // Whether an element is somewhere inside another
    private static bool Within(ulong* element, ulong* inside, Shape shape, int depth)
    {
        if (depth > ForgeJSONObjects.Deepest) return true;
        int count = (int)element[shape[Size]];
        var items = (ulong*)element[shape[Items]];
        for (int i = 0; i < count; i++)
        {
            var child = (ulong*)Item(items, i);
            if (child == inside || (child != null && Within(child, inside, shape, depth + 1))) return true;
        }

        return false;
    }

    // An XmlElement[] of these
    private static ulong* Array(ulong* f, Shape shape, List<ulong> items)
    {
        ulong* array = NewArray(f, shape, Items, items.Count);
        for (int i = 0; i < items.Count; i++) SetItem(array, i, items[i]);
        return array;
    }

    private static void Collect(ulong* element, Shape shape, StringBuilder text, int depth)
    {
        if (element == null || depth > ForgeJSONObjects.Deepest) return;
        text.Append(Text((ulong*)element[shape[Content]]));
        int count = (int)element[shape[Size]];
        var items = (ulong*)element[shape[Items]];
        for (int i = 0; i < count; i++) Collect((ulong*)Item(items, i), shape, text, depth + 1);
    }

    private static void Escaped(StringBuilder out_, ReadOnlySpan<char> text)
    {
        foreach (char c in text)
        {
            switch (c)
            {
                case '&': out_.Append("&amp;"); break;
                case '<': out_.Append("&lt;"); break;
                case '>': out_.Append("&gt;"); break;
                case '"': out_.Append("&quot;"); break;
                case '\'': out_.Append("&apos;"); break;
                default: out_.Append(c); break;
            }
        }
    }

    private static void Write(StringBuilder out_, ulong* element, Shape shape, string indent, int depth)
    {
        if (depth > ForgeJSONObjects.Deepest) throw new Malformed($"XML.stringify went deeper than {ForgeJSONObjects.Deepest}");
        string name = Text((ulong*)element[shape[Tag]]) ?? "";
        if (name.Length == 0) throw new Malformed("an element without a name cannot be written");
        bool lines = indent.Length > 0;
        if (lines && depth > 0) out_.Append('\n');
        for (int i = 0; i < depth; i++) out_.Append(indent);
        out_.Append('<').Append(name);
        int attributes = (int)element[shape[Attributes]];
        for (int i = 0; i < attributes; i++)
        {
            out_.Append(' ').Append(Text((ulong*)Item((ulong*)element[shape[Names]], i))).Append("=\"");
            Escaped(out_, Text((ulong*)Item((ulong*)element[shape[Values]], i)));
            out_.Append('"');
        }

        int count = (int)element[shape[Size]];
        var items = (ulong*)element[shape[Items]];
        string own = Text((ulong*)element[shape[Content]]) ?? "";
        if (count == 0)
        {
            if (own.Length == 0)
            {
                out_.Append("/>");
                return;
            }

            out_.Append('>');
            Escaped(out_, own);
            out_.Append("</").Append(name).Append('>');
            return;
        }

        out_.Append('>');
        if (own.Length > 0)
        {
            if (lines)
            {
                out_.Append('\n');
                for (int i = 0; i <= depth; i++) out_.Append(indent);
            }

            Escaped(out_, own);
        }

        for (int i = 0; i < count; i++) Write(out_, (ulong*)Item(items, i), shape, indent, depth + 1);
        if (lines) out_.Append('\n');
        for (int i = 0; i < depth && lines; i++) out_.Append(indent);
        out_.Append("</").Append(name).Append('>');
    }

    // An element as read
    private sealed class Read(string name)
    {
        public string Name { get; } = name;

        public List<(string Name, string Value)> Attributes { get; } = [];

        public List<Read> Children { get; } = [];

        public string Text { get; set; } = "";
    }

    private sealed class Malformed(string message) : Exception(message);

    private sealed class Reader(string text)
    {
        private readonly string _text = text;
        private int _at;
        private int _line = 1;

        private bool Done => _at >= _text.Length;

        public Read Document()
        {
            if (Peek() == '﻿') _at++;
            Misc();
            if (Peek() != '<' || Done) throw Fail("expected the root element" + Found());
            Read root = Element(0);
            Misc();
            if (!Done) throw Fail("only one root element is allowed" + Found());
            return root;
        }

        private char Peek() => _at < _text.Length ? _text[_at] : '\0';

        private char Next()
        {
            if (Done) throw Fail("the text ends inside a tag");
            char c = _text[_at++];
            if (c == '\n') _line++;
            return c;
        }

        private Malformed Fail(string message) => new($"XML line {_line}: {message}");

        private string Found()
        {
            if (Done) return " at the end";
            char c = Peek();
            return $", found '{(char.IsHighSurrogate(c) && _at + 1 < _text.Length ? _text.Substring(_at, 2) : c.ToString())}'";
        }

        private bool StartsWith(string mark) => string.CompareOrdinal(_text, _at, mark, 0, mark.Length) == 0;

        private void Skip(string mark)
        {
            if (!StartsWith(mark)) throw Fail($"expected '{mark}'{Found()}");
            for (int i = 0; i < mark.Length; i++) Next();
        }

        // Up to and past an end mark
        private void SkipPast(string mark, string what)
        {
            int end = _text.IndexOf(mark, _at, StringComparison.Ordinal);
            if (end < 0)
            {
                throw Fail(what + " is not closed");
            }

            while (_at < end + mark.Length) Next();
        }

        private static bool Space(char c) => c is ' ' or '\t' or '\r' or '\n';

        private void SkipSpaces()
        {
            while (!Done && Space(Peek())) Next();
        }

        // Spaces, comments, processing instructions and the DOCTYPE: around the root
        private void Misc()
        {
            while (true)
            {
                SkipSpaces();
                if (StartsWith("<?")) SkipPast("?>", "a processing instruction");
                else if (StartsWith("<!--")) SkipPast("-->", "a comment");
                else if (StartsWith("<!DOCTYPE")) Doctype();
                else break;
            }
        }

        private void Doctype()
        {
            int depth = 0;
            while (true)
            {
                if (Done) throw Fail("the DOCTYPE is not closed");
                char c = Next();
                if (c == '[') depth++;
                else if (c == ']') depth--;
                else if (c == '>' && depth == 0) break;
            }
        }

        private static bool NameChar(char c) => !Space(c) && c is not ('/' or '>' or '=' or '<' or '"' or '\'');

        private string Name()
        {
            int start = _at;
            while (!Done && NameChar(Peek())) Next();
            if (_at == start) throw Fail("expected a name" + Found());
            return _text[start.._at];
        }

        private Read Element(int depth)
        {
            if (depth > ForgeJSONObjects.Deepest) throw Fail($"elements nest deeper than {ForgeJSONObjects.Deepest}");
            Skip("<");
            string name = Name();
            var element = new Read(name);
            List<(string Name, string Value)> attributes = element.Attributes;
            List<Read> children = element.Children;
            while (true)
            {
                SkipSpaces();
                if (StartsWith("/>"))
                {
                    Skip("/>");
                    return element;
                }

                if (Peek() == '>' && !Done)
                {
                    Next();
                    break;
                }

                string key = Name();
                SkipSpaces();
                Skip("=");
                SkipSpaces();
                char quote = Peek();
                if (quote is not ('"' or '\'') || Done) throw Fail($"expected a quoted value for '{key}'{Found()}");
                Next();
                var value = new StringBuilder();
                while (Peek() != quote || Done)
                {
                    if (Done) throw Fail($"the value of '{key}' is not closed");
                    if (Peek() == '<') throw Fail($"'<' in the value of '{key}'");
                    if (Peek() == '&') Entity(value);
                    else value.Append(Next());
                }

                Next();
                if (attributes.Exists(p => p.Name == key)) throw Fail($"'{key}' is given twice");
                attributes.Add((key, value.ToString()));
            }

            // Its text in runs, CDATA kept whole: between child elements a run's edges are layout
            var runs = new List<(string Text, bool Whole)>();
            var run = new StringBuilder();
            while (true)
            {
                if (Done) throw Fail($"<{name}> is not closed");
                char c = Peek();
                if (c == '&')
                {
                    Entity(run);
                    continue;
                }

                if (c != '<')
                {
                    run.Append(Next());
                    continue;
                }

                // A run of text ends at a tag; one of only spaces and line ends is layout
                string text = run.ToString();
                run.Clear();
                if (!string.IsNullOrWhiteSpace(text)) runs.Add((text, false));
                if (StartsWith("</"))
                {
                    Skip("</");
                    string closing = Name();
                    if (closing != name) throw Fail($"<{name}> is closed by </{closing}>");
                    SkipSpaces();
                    Skip(">");
                    break;
                }

                if (StartsWith("<!--"))
                {
                    SkipPast("-->", "a comment");
                }
                else if (StartsWith("<![CDATA["))
                {
                    Skip("<![CDATA[");
                    int end = _text.IndexOf("]]>", _at, StringComparison.Ordinal);
                    if (end < 0) throw Fail("a CDATA section is not closed");
                    int from = _at;
                    while (_at < end) Next();
                    runs.Add((_text[from..end], true));
                    Skip("]]>");
                }
                else if (StartsWith("<?"))
                {
                    SkipPast("?>", "a processing instruction");
                }
                else
                {
                    children.Add(Element(depth + 1));
                }
            }

            var own = new StringBuilder();
            bool mixed = children.Count > 0;
            for (int i = 0; i < runs.Count; i++)
            {
                // Runs parted by elements, their layout trimmed, are parted by a space
                if (mixed && i > 0) own.Append(' ');
                own.Append(mixed && !runs[i].Whole ? runs[i].Text.Trim(' ', '\t', '\r', '\n') : runs[i].Text);
            }

            element.Text = own.ToString();
            return element;
        }

        // &lt; &gt; &amp; &quot; &apos; &#65; &#x41;
        private void Entity(StringBuilder into)
        {
            Skip("&");
            int end = _text.IndexOf(';', _at);
            if (end < 0 || end - _at > 10) throw Fail("an entity is not closed with ';'");
            string name = _text[_at..end];
            while (_at <= end) Next();
            switch (name)
            {
                case "lt": into.Append('<'); return;
                case "gt": into.Append('>'); return;
                case "amp": into.Append('&'); return;
                case "quot": into.Append('"'); return;
                case "apos": into.Append('\''); return;
            }

            if (name.StartsWith('#'))
            {
                bool hex = name.StartsWith("#x", StringComparison.OrdinalIgnoreCase);
                string digits = name[(hex ? 2 : 1)..];
                if (digits.Length > 0
                    && int.TryParse(digits, hex ? NumberStyles.AllowHexSpecifier : NumberStyles.None, CultureInfo.InvariantCulture, out int code)
                    && code is >= 0 and <= 0x10FFFF and not (>= 0xD800 and <= 0xDFFF))
                {
                    into.Append(char.ConvertFromUtf32(code));
                    return;
                }

                throw Fail($"'&{name};' is not a character");
            }

            throw Fail($"unknown entity '&{name};'");
        }
    }
}
