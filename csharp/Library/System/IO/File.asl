module System.IO
{
    import { List } from System.Collections;
    import { Strings } from System.Text;

    /**
     * Reading and writing whole files (where the host allows the disk).
     *
     * Reading and writing whole files.
     *
     * What the operating system owns is `extern`, and a host binds it on purpose (`System.IO.File.readAllText`,
     * `System.IO.Directory.list`...): a host that forbids disk access binds none of them, and a script that reaches
     * for one there fails loudly. Whole files only. A stream is a position and a buffer and a set of failure modes,
     * and it is worth building deliberately rather than falling out of a convenience function.
     *
     * @example
     * const save = File.readAllText(path);
     * if (save == null) { startNew(); }
     * File.writeAllText(path, JSON.stringify(state));
     */
    public static class File
    {
        // ---- later ---------------------------------------------------------------------------------
        /**
         * Promises: `const text = await File.readAllTextAsync(path);`.
         * The work is done when the loop gets to it, on the script's one thread; what the promise holds
         * is what the blocking call answers (null when the read failed), so the two are checked alike.
         *
         * @param path The file.
         * @returns A promise of its text, or null.
         */
        public static async function readAllTextAsync(path: string): Promise<string> { return File.readAllText(path); }

        /**
         * A file's bytes, later.
         *
         * @param path The file.
         * @returns A promise of its bytes, or null.
         */
        public static async function readAllBytesAsync(path: string): Promise<byte[]> { return File.readAllBytes(path); }

        /**
         * Writes a file's text, later.
         *
         * @param path The file.
         * @param text Its text.
         * @returns A promise of whether it was written.
         */
        public static async function writeAllTextAsync(path: string, text: string): Promise<bool> { return File.writeAllText(path, text); }

        /**
         * Writes a file's bytes, later.
         *
         * @param path The file.
         * @param bytes Its bytes.
         * @returns A promise of whether it was written.
         */
        public static async function writeAllBytesAsync(path: string, bytes: byte[]): Promise<bool> { return File.writeAllBytes(path, bytes); }

        /**
         * Adds text at a file's end, later.
         *
         * @param path The file.
         * @param text The text.
         * @returns A promise of whether it was written.
         */
        public static async function appendAllTextAsync(path: string, text: string): Promise<bool> { return File.appendAllText(path, text); }

        // ---- here, now -----------------------------------------------------------------------------

        /**
         * @param path A path.
         * @returns Whether a file is there.
         */
        public extern static function exists(path: string): bool;

        /**
         * A file's text (UTF-8).
         *
         * Null when it could not be read - missing, unreadable, a directory.
         *
         * @param path The file.
         * @returns Its text, or null.
         */
        public extern static function readAllText(path: string): string;

        /**
         * A file's bytes.
         *
         * @param path The file.
         * @returns Its bytes, or null when it could not be read.
         */
        public extern static function readAllBytes(path: string): byte[];

        /**
         * `ok` says whether it could be read, without the caller comparing against null and guessing why.
         *
         * @param path The file.
         * @param ok Whether it was read.
         * @returns Its text.
         */
        public static function readAllText(path: string, out ok: bool): string
        {
            const text = File.readAllText(path);
            ok = text != null;
            return text;
        }

        /**
         * Split on either line ending, and a trailing newline does not make a last empty line - which
         * is what a text file ending the way text files end would otherwise produce.
         *
         * @param path The file.
         * @returns Its lines (empty when it could not be read).
         */
        public static function readAllLines(path: string): List<string>
        {
            const lines = new List<string>();
            const text = File.readAllText(path);
            if (text != null) { foreach (const line in Strings.lines(text)) { lines.add(line); } }
            return lines;
        }

        /**
         * Writes a file's text (UTF-8), replacing what was there.
         *
         * @param path The file.
         * @param text Its text.
         * @returns Whether it was written.
         */
        public extern static function writeAllText(path: string, text: string): bool;

        /**
         * Writes a file's bytes, replacing what was there.
         *
         * @param path The file.
         * @param bytes Its bytes.
         * @returns Whether it was written.
         */
        public extern static function writeAllBytes(path: string, bytes: byte[]): bool;

        /**
         * Writes lines, each ending in a newline.
         *
         * @param path The file.
         * @param lines The lines.
         * @returns Whether it was written.
         */
        public static function writeAllLines(path: string, lines: List<string>): bool
        {
            const parts = lines.toArray();
            return File.writeAllText(path, parts.length == 0 ? "" : "\n".join(parts) + "\n");
        }

        /**
         * Adds text at a file's end (making it when it is not there).
         *
         * @param path The file.
         * @param text The text.
         * @returns Whether it was written.
         */
        public extern static function appendAllText(path: string, text: string): bool;

        /**
         * @param path The file.
         * @returns Whether it was deleted.
         */
        public extern static function delete(path: string): bool;

        /**
         * Copies a file.
         *
         * @param from The file.
         * @param to Where to.
         * @param options `overwrite` (false): replace a file there.
         * @returns Whether it was copied.
         */
        public static function copy(from: string, to: string, { overwrite = false }: { overwrite?: bool }): bool
        {
            return File.copyFile(from, to, overwrite);
        }

        private extern static function copyFile(from: string, to: string, overwrite: bool): bool;

        /**
         * Moves (or renames) a file.
         *
         * @param from The file.
         * @param to Where to.
         * @returns Whether it was moved.
         */
        public extern static function move(from: string, to: string): bool;

        /**
         * Bytes, or -1 when the file is not there rather than 0 - an empty file and a missing one are
         * different answers and a caller that treats them the same should have to say so.
         *
         * @param path The file.
         * @returns Its size in bytes, or -1.
         */
        public extern static function size(path: string): long;

        /**
         * When it was last written.
         *
         * Milliseconds since the Unix epoch, or -1. The same clock as DateTime, so the two compare.
         *
         * @param path The file.
         * @returns Unix milliseconds, or -1.
         */
        public extern static function modifiedAt(path: string): long;
    }
}