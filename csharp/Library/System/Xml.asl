module System
{
    /**
     * XML documents read into elements and written back; all of it native.
     *
     * `XML.parse` gives the document's root as an `XmlElement`; the declaration, comments, processing instructions and
     * the DOCTYPE are passed over. An element holds its name (with its prefix, `svg:rect`), its attributes in their
     * order, its child elements and its own text (text and CDATA, entities read; in an element that holds elements
     * too, each run of text between them is trimmed of the spaces and line ends around it and the runs are joined by a
     * space).
     *
     * @example
     * import { XML, XmlElement } from System;
     * const root = XML.parse("<items><item id=\"1\">Sword</item><item id=\"2\">Shield</item></items>");
     * root[1]["id"]                          // "2": the second child, its attribute id
     * root.find("item").text                 // "Sword"
     * root.add(new XmlElement("item", "Bow").set("id", 3));
     * const text = XML.stringify(root);
     */
    public static class XML
    {
        /**
         * Reads an XML document.
         *
         * @param text The document.
         * @returns Its root element.
         * @throws FormatException The text is not well-formed XML (the message gives the line).
         * @example
         * XML.parse("<a x=\"1\"><b/></a>")[0].name   // "b"
         */
        public extern static function parse(text: string): XmlElement;

        /**
         * Writes an element and everything in it as XML.
         *
         * @param element The element.
         * @param indent What each level is indented by; `""` writes it all on one line.
         * @returns The XML, without a declaration.
         * @throws FormatException An element has no name.
         */
        public extern static function stringify(element: XmlElement, indent = "  "): string;

        /**
         * Text made safe to put in XML: `& < > " '` as entities.
         *
         * @param text The text.
         * @returns It escaped.
         * @example
         * XML.escape("a < b")   // "a &lt; b"
         */
        public extern static function escape(text: string): string;
    }

    /**
     * One XML element: its children by position (`element[0]`), its attributes by name (`element["id"]`).
     *
     * @example
     * const item = new XmlElement("item", "Lantern").set("id", 7);
     * item["id"]                 // "7"
     * item["id"] = "8";
     * item.add(new XmlElement("glow"));
     * item[0].name               // "glow"
     */
    public class XmlElement
    {
        private tag: string;
        private names: string[] = [];
        private values: string[] = [];
        private attributeCount = 0;
        private items: XmlElement[] = [];
        private size = 0;
        private content: string;

        /**
         * A new element.
         *
         * @param name Its name.
         * @param text Its text.
         */
        public XmlElement(name: string, text = "")
        {
            self.tag = name;
            self.content = text;
        }

        /** Its name. */
        public name: string { public get { return self.tag; } }

        /** Its own text (its children's left out); set, it replaces it. */
        public text: string
        {
            public get { return self.content; }
            public set { self.content = value; }
        }

        /** How many child elements it has. */
        public count: int { public get { return self.size; } }

        /** The child element at a position (`OutOfRangeException` where it has none). */
        public self[index: int]: XmlElement
        {
            public get { return self.childAt(index); }
        }

        /** An attribute's value (null when it has none); set, null takes it away. */
        public self[name: string]: string?
        {
            public get { return self.attribute(name); }
            public set { self.setAttribute(name, value); }
        }

        /**
         * An attribute's value.
         *
         * @param name The attribute's name.
         * @returns Its value, or null when it has none.
         */
        public extern function attribute(name: string): string?;

        /**
         * Sets an attribute.
         *
         * @param name The attribute's name.
         * @param value Its value; a number or a bool is written as text (`7`, `1.5`, `true`).
         * @returns The element.
         */
        public extern function set(name: string, value: string | int | long | double | bool): XmlElement;

        /**
         * @param name The attribute's name.
         * @returns Whether it had it, now taken away.
         */
        public extern function removeAttribute(name: string): bool;

        /** @returns Its attributes' names, in order. */
        public extern function attributes(): string[];

        /**
         * @param name A name; `"*"` for all.
         * @returns The child elements of that name, in order.
         */
        public extern function children(name = "*"): XmlElement[];

        /**
         * @param path Names parted by `/`, `*` for any name: `"item"`, `"items/item"`.
         * @returns The first element down it, or null.
         */
        public extern function find(path: string): XmlElement?;

        /**
         * @param path Names parted by `/`, `*` for any name.
         * @returns Every element down it, in order.
         */
        public extern function findAll(path: string): XmlElement[];

        /**
         * Puts a child element last.
         *
         * @param child The child.
         * @returns The element (not the child).
         * @throws InvalidOperationException The child is the element, or holds it.
         */
        public extern function add(child: XmlElement): XmlElement;

        /**
         * Takes a child element out.
         *
         * @param child The child (one of its own, as `self[i]` or `find` gave it).
         * @returns Whether it was there.
         */
        public extern function remove(child: XmlElement): bool;

        /** @returns All the text in it: its own, then its children's, deep. */
        public extern function innerText(): string;

        /** @returns It as XML, indented. */
        public override function toString(): string { return XML.stringify(self); }

        private extern function childAt(index: int): XmlElement;

        private extern function setAttribute(name: string, value: string?);
    }
}
