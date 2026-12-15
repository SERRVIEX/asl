module System.IO
{
    /**
     * Paths as text.
     *
     * Paths as text, which is all a path is until something opens it. Pure string work, native, so it runs the same
     * whether or not the host allows disk access - and it is the part that is easy to get subtly wrong.
     *
     * @example
     * Path.join("saves", "slot1.json")   // "saves/slot1.json"
     * Path.extension("a/b.png")           // ".png"
     */
    public static class Path
    {
        /**
         * Forward slashes, everywhere. Windows accepts them in every API that takes a path, and a program that picks
         * a separator by platform ends up with both in one string. A backslash is read as one too.
         *
         * @returns "/".
         */
        public static function separator(): string { return "/"; }

        /**
         * The right one when it is absolute or the left is empty, else the two with one separator between.
         *
         * @param left The first part.
         * @param right The second.
         * @returns The path.
         */
        public extern static function join(left: string, right: string): string;

        /**
         * From the root (a slash or a backslash), or from a Windows drive: one letter, a colon, a slash (`C:a` is not:
         * it is the drive's own current directory).
         *
         * @param path A path.
         * @returns Whether it is absolute.
         */
        public extern static function isAbsolute(path: string): bool;

        /**
         * Everything after the last separator.
         *
         * @param path A path.
         * @returns Its last part: "b.png".
         */
        public extern static function fileName(path: string): string;

        /**
         * The extension WITH its dot, because that is how it is written everywhere it is used. A leading dot is not
         * an extension: `.gitignore` is a name.
         *
         * @param path A path.
         * @returns ".png", or "".
         */
        public extern static function extension(path: string): string;

        /**
         * The path with its extension taken off, where it is: `a/b.tar.gz` is `a/b.tar` (`fileName` first for the
         * name alone).
         *
         * @param path A path.
         * @returns It without its extension.
         */
        public extern static function withoutExtension(path: string): string;

        /**
         * Everything before the last separator: "" with none, "/" for one at the start.
         *
         * @param path A path.
         * @returns Its directory.
         */
        public extern static function directory(path: string): string;

        /**
         * `a/./b/../c` becomes `a/c`. Text only: it never asks the disk what anything is, so it is the same answer on
         * every platform and for a path that does not exist.
         *
         * @param path A path.
         * @returns It without `.` and `..`.
         */
        public extern static function normalise(path: string): string;
    }
}