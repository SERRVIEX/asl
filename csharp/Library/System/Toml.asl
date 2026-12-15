module System
{
    /**
     * A value a TOML document holds: a string, a number, a bool, a table or an array. A date or a time is its text.
     *
     * Narrowed with `is` before use: `if (value is int) { ... }`.
     */
    public type TomlValue = string | int | long | double | bool | TomlTable | TomlArray;

    /**
     * TOML documents read into tables and written back; all of it native.
     *
     * `TOML.parse` reads a document into a `TomlTable`: its keys in order, a value each. A string is a `string`, an
     * integer an `int` (a `long` when it does not fit), a float a `double`, a boolean a `bool`, a table a `TomlTable`,
     * an array a `TomlArray`; dates and times stay their text (`"1979-05-27T07:32:00Z"`). `TOML.stringify` writes a
     * table as a document: its plain values first, then its tables as `[headers]` and its arrays of tables as
     * `[[headers]]`.
     *
     * A table reaches its values by a path: keys parted by `.`, a key bare or quoted (`"a.b"`), any key followed by
     * `[index]`s: `server.port`, `mods[0].name`, `site."example.com"`.
     *
     * @example
     * import { TOML } from System;
     * const config = TOML.parse("title = \"Example\"\n[server]\nport = 8080");
     * config.getInt("server.port")                 // 8080
     * config.set("server.limits.players", 64);     // the table limits made on the way
     * const text = TOML.stringify(config);
     */
    public static class TOML
    {
        /**
         * Reads a TOML document.
         *
         * @param text The document.
         * @returns Its root table.
         * @throws FormatException The text is not TOML (the message gives the line).
         * @example
         * const settings = TOML.parse("name = \"Ada\"\nlevel = 3");
         * settings.getInt("level")   // 3
         */
        public extern static function parse(text: string): TomlTable;

        /**
         * Writes a table as a TOML document.
         *
         * @param table The root table.
         * @returns The document, one key or header to a line.
         * @throws FormatException A table holds itself.
         * @example
         * TOML.stringify(new TomlTable().set("name", "Ada").set("stats.hp", 10))
         * // name = "Ada"
         * //
         * // [stats]
         * // hp = 10
         */
        public extern static function stringify(table: TomlTable): string;
    }

    /**
     * A TOML table: keys in order, a value each, reached by path. `TOML.parse` gives the document's root as one.
     *
     * @example
     * const doc = TOML.parse("[server]\nport = 8080");
     * doc.getInt("server.port")              // 8080
     * doc["server.host"] = "localhost";
     * doc.has("server.secure")               // false
     * const port = doc["server.port"];       // a TomlValue
     * if (port is int) { ... }
     */
    public class TomlTable
    {
        private names: string[] = [];
        private items: TomlValue[] = [];
        private size = 0;

        /** An empty table. */
        public TomlTable() {}

        /** How many keys it has. */
        public count: int { public get { return self.size; } }

        /** The value at a path (null when it leads nowhere); set, the tables on the way are made, null taking it away. */
        public self[path: string]: TomlValue?
        {
            public get { return self.get(path); }
            public set { self.set(path, value); }
        }

        /**
         * The value at a path.
         *
         * @param path The path: `server.port`, `mods[0].name`.
         * @returns The value, or null when the path leads nowhere.
         * @throws FormatException The path is malformed.
         * @throws InvalidOperationException A step on the way is not a table (or not an array, for an `[index]`).
         */
        public extern function get(path: string): TomlValue?;

        /**
         * A string at a path.
         *
         * @param path The path.
         * @param otherwise What is given when there is nothing there.
         * @returns The string.
         * @throws InvalidCastException The value there is not a string.
         */
        public extern function getString(path: string, otherwise: string? = null): string?;

        /**
         * An int at a path.
         *
         * @param path The path.
         * @param otherwise What is given when there is nothing there.
         * @returns The int.
         * @throws InvalidCastException The value there is not a whole number, or does not fit an int.
         * @example
         * config.getInt("server.port", 8080)
         */
        public extern function getInt(path: string, otherwise = 0): int;

        /**
         * A long at a path.
         *
         * @param path The path.
         * @param otherwise What is given when there is nothing there.
         * @returns The long.
         * @throws InvalidCastException The value there is not a whole number.
         */
        public extern function getLong(path: string, otherwise: long = 0): long;

        /**
         * A number at a path, as a double (an integer too).
         *
         * @param path The path.
         * @param otherwise What is given when there is nothing there.
         * @returns The double.
         * @throws InvalidCastException The value there is not a number.
         */
        public extern function getDouble(path: string, otherwise = 0.0): double;

        /**
         * A bool at a path.
         *
         * @param path The path.
         * @param otherwise What is given when there is nothing there.
         * @returns The bool.
         * @throws InvalidCastException The value there is not a bool.
         */
        public extern function getBool(path: string, otherwise = false): bool;

        /**
         * A table at a path.
         *
         * @param path The path.
         * @returns The table (the same one: changing it changes the document), or null when there is nothing there.
         * @throws InvalidCastException The value there is not a table.
         */
        public extern function getTable(path: string): TomlTable?;

        /**
         * An array at a path.
         *
         * @param path The path.
         * @returns The array (the same one), or null when there is nothing there.
         * @throws InvalidCastException The value there is not an array.
         */
        public extern function getArray(path: string): TomlArray?;

        /**
         * Sets the value at a path, making the tables missing on the way.
         *
         * @param path The path; its last key is added last when the table has none of it.
         * @param value The value; null takes the key away.
         * @returns The table (not the one set in).
         * @throws InvalidOperationException A step on the way is not a table.
         * @example
         * config.set("server.port", 9090).set("server.host", "localhost");
         */
        public extern function set(path: string, value: TomlValue?): TomlTable;

        /**
         * @param path The path.
         * @returns Whether there is a value at it.
         */
        public extern function has(path: string): bool;

        /**
         * Takes the value at a path away: a key out of its table, an item out of its array.
         *
         * @param path The path.
         * @returns Whether there was one.
         */
        public extern function remove(path: string): bool;

        /** @returns Its keys, in order. */
        public extern function keys(): string[];

        /** @returns It as a TOML document. */
        public override function toString(): string { return TOML.stringify(self); }
    }

    /**
     * A TOML array: its items by position.
     *
     * @example
     * const mods = config.getArray("mods");
     * for (let i = 0; i < mods.length; i++) { const mod = mods.getTable(i); }
     * foreach (const mod in mods.tables()) { mod.getString("name") }
     * config.set("tags", new TomlArray().add("fast").add("small"));
     */
    public class TomlArray
    {
        private items: TomlValue[] = [];
        private size = 0;

        /** An empty array. */
        public TomlArray() {}

        /** How many items it has. */
        public length: int { public get { return self.size; } }

        /** The item at a position; set, it is replaced. */
        public self[index: int]: TomlValue
        {
            public get { return self.get(index); }
            public set { self.set(index, value); }
        }

        /**
         * @param index The position, from 0.
         * @returns The item there.
         * @throws OutOfRangeException There is no item there.
         */
        public extern function get(index: int): TomlValue;

        /**
         * @param index The position.
         * @returns The string there.
         * @throws InvalidCastException The item is not a string.
         */
        public extern function getString(index: int): string;

        /**
         * @param index The position.
         * @returns The int there.
         * @throws InvalidCastException The item is not a whole number, or does not fit an int.
         */
        public extern function getInt(index: int): int;

        /**
         * @param index The position.
         * @returns The long there.
         * @throws InvalidCastException The item is not a whole number.
         */
        public extern function getLong(index: int): long;

        /**
         * @param index The position.
         * @returns The number there, as a double.
         * @throws InvalidCastException The item is not a number.
         */
        public extern function getDouble(index: int): double;

        /**
         * @param index The position.
         * @returns The bool there.
         * @throws InvalidCastException The item is not a bool.
         */
        public extern function getBool(index: int): bool;

        /**
         * @param index The position.
         * @returns The table there (an array of tables is `[[name]]`).
         * @throws InvalidCastException The item is not a table.
         */
        public extern function getTable(index: int): TomlTable;

        /**
         * @param index The position.
         * @returns The array there.
         * @throws InvalidCastException The item is not an array.
         */
        public extern function getArray(index: int): TomlArray;

        /**
         * Replaces an item.
         *
         * @param index The position.
         * @param value The new item.
         * @returns The array.
         */
        public extern function set(index: int, value: TomlValue): TomlArray;

        /**
         * Puts an item last.
         *
         * @param value The item.
         * @returns The array.
         */
        public extern function add(value: TomlValue): TomlArray;

        /**
         * Takes an item out, those after it moving down.
         *
         * @param index The position.
         * @throws OutOfRangeException There is no item there.
         */
        public extern function removeAt(index: int);

        /** @returns Its items, in a new array. */
        public extern function values(): TomlValue[];

        /**
         * Its items as tables: an array of tables (`[[mods]]`) to go through.
         *
         * @returns Them, in a new array.
         * @throws InvalidCastException An item is not a table.
         */
        public function tables(): TomlTable[]
        {
            const made = new TomlTable[self.size];
            for (let i = 0; i < self.size; i++) { made[i] = self.getTable(i); }
            return made;
        }

        /** @returns It as TOML writes an array: `[1, 2, 3]`. */
        public override function toString(): string { return self.inline(); }

        private extern function inline(): string;
    }
}
