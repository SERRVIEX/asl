module System.Text
{
    import { List } from System.Collections;

    /**
     * Text built a piece at a time, joined once at the end.
     *
     * Building a string a piece at a time.
     *
     * Concatenating in a loop copies everything written so far on every append, so a loop that builds
     * an N-character string does N squared work. This keeps the pieces and joins them once - which is
     * the whole reason the type exists, in every language that has one.
     *
     * @example
     * const b = new StringBuilder();
     * foreach (const row in rows) { b.append(row.name).append(": ").appendLine("" + row.score); }
     * const text = b.toString();
     */
    public class StringBuilder
    {
        private parts: List<string>;
        private _length: int;

        /** Empty. */
        public StringBuilder() { self.parts = new List<string>(); self._length = 0; }

        /**
         * @returns How many code points it holds.
         */
        public function length(): int { return self._length; }

        /**
         * Adds a value as text (null adds nothing).
         *
         * @param value Anything.
         * @returns The builder.
         */
        public function append(value: any): StringBuilder
        {
            if (value == null) { return self; }
            const text = "" + value;
            self.parts.add(text);
            self._length = self._length + text.length;
            return self;
        }

        /**
         * Adds text and a line ending.
         *
         * @param text The text.
         * @returns The builder.
         */
        public function appendLine(text: string): StringBuilder { return self.append(text).append("\n"); }

        /** Empties it. */
        public function clear() { self.parts.clear(); self._length = 0; }

        /**
         * @returns The text built.
         */
        public override function toString(): string
        {
            const parts = new string[self.parts.count()];
            for (let i = 0; i < self.parts.count(); i = i + 1) { parts[i] = self.parts.get(i); }
            return "".join(parts);
        }
    }
}
