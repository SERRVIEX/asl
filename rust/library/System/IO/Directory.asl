module System.IO
{
    import { List } from System.Collections;
    import { Strings } from System.Text;

    /**
     * Directories: is it there, make it, list it, remove it.
     *
     * Directories: is it there, make it, list it, remove it.
     *
     * Listings come back as full paths rather than names. A name is one `Path.fileName` away, and a
     * path that has to be rejoined by hand is the one people get wrong - particularly a recursive
     * listing, where the name alone has lost where it came from.
     */
    public static class Directory
    {
        /**
         * @param path A path.
         * @returns Whether a directory is there.
         */
        public extern static function exists(path: string): bool;

        /**
         * Makes a directory.
         *
         * Every missing parent too, and "it was already there" is success: the caller asked for the
         * directory to exist, not to have been the one that made it.
         *
         * @param path The directory.
         * @returns Whether it is there now.
         */
        public extern static function create(path: string): bool;

        /**
         * Deletes a directory.
         *
         * Refuses a non-empty directory unless `recursive`, so an accident costs an error and not a
         * tree.
         *
         * @param path The directory.
         * @param options `recursive` (false): with all that is in it.
         * @returns Whether it was deleted.
         */
        public static function delete(path: string, { recursive = false }: { recursive?: bool }): bool
        {
            return Directory.remove(path, recursive);
        }

        /**
         * What a directory holds, files and directories, as full paths.
         *
         * Sorted, so a listing is the same listing twice running.
         *
         * @param path The directory.
         * @param options `recursive` (false).
         * @returns The paths.
         */
        public static function entries(path: string, { recursive = false }: { recursive?: bool }): List<string>
        {
            return Directory.collect(Directory.list(path, 0, recursive));
        }

        /**
         * The files a directory holds, as full paths, sorted.
         *
         * @param path The directory.
         * @param options `recursive` (false).
         * @returns The paths.
         */
        public static function files(path: string, { recursive = false }: { recursive?: bool }): List<string>
        {
            return Directory.collect(Directory.list(path, 1, recursive));
        }

        /**
         * The directories a directory holds, as full paths, sorted.
         *
         * @param path The directory.
         * @param options `recursive` (false).
         * @returns The paths.
         */
        public static function directories(path: string, { recursive = false }: { recursive?: bool }): List<string>
        {
            return Directory.collect(Directory.list(path, 2, recursive));
        }

        /**
         * Files whose extension matches, compared without case because a file system may or may not.
         * The dot is optional: "png" and ".png" ask the same question.
         *
         * @param path The directory.
         * @param extension "png" or ".png".
         * @param options `recursive` (false).
         * @returns The paths.
         */
        public static function filesWith(path: string, extension: string, { recursive = false }: { recursive?: bool }): List<string>
        {
            let wanted = extension;
            if (!Strings.isEmpty(wanted) && !wanted.startsWith(".")) { wanted = "." + wanted; }
            wanted = wanted.toLower();

            const kept = new List<string>();
            const all = Directory.files(path, {recursive: recursive});
            for (let i = 0; i < all.count(); i = i + 1)
            {
                if (Path.extension(all[i]).toLower() == wanted) { kept.add(all[i]); }
            }
            return kept;
        }

        /**
         * @returns The working directory.
         */
        public extern static function current(): string;

        /**
         * @returns The system's directory for temporary files.
         */
        public extern static function temporary(): string;

        private extern static function remove(path: string, recursive: bool): bool;
        // `want`: 0 everything, 1 files, 2 directories. One binding rather than three.
        private extern static function list(path: string, want: int, recursive: bool): string[];

        // An unreadable directory lists as empty rather than as null: a caller iterating a listing
        // should not have to check first, and "nothing you may see" is the honest answer.
        private static function collect(found: string[]): List<string>
        {
            const made = new List<string>();
            if (found == null) { return made; }
            for (let i = 0; i < found.length; i = i + 1) { made.add(found[i]); }
            return made;
        }
    }
}
