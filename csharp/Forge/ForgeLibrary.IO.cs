#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Forge;

/// <summary>Path's externs: paths as text, forward slashes everywhere (a backslash read as one too).</summary>
internal static unsafe partial class ForgeLibrary
{
    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> IONamed(string name) => name switch
    {
        "System.IO.Path.join" => &PathJoin,
        "System.IO.Path.isAbsolute" => &PathIsAbsolute,
        "System.IO.Path.fileName" => &PathFileName,
        "System.IO.Path.extension" => &PathExtension,
        "System.IO.Path.withoutExtension" => &PathWithoutExtension,
        "System.IO.Path.directory" => &PathDirectory,
        "System.IO.Path.normalise" => &PathNormalise,
        _ => null,
    };

    private static bool IsSeparator(char c) => c is '/' or '\\';

    // From the root (a slash or a backslash), or from a Windows drive: one letter, a colon, a separator ("C:a" is not:
    // it is relative to the drive's own current directory)
    private static bool IsAbsolute(string path)
        => path.Length > 0 && (IsSeparator(path[0]) || (path.Length >= 3 && char.IsAsciiLetter(path[0]) && path[1] == ':' && IsSeparator(path[2])));

    // How much of an absolute path is its root: "/" or a drive and its separator
    private static int RootLength(string path) => !IsAbsolute(path) ? 0 : IsSeparator(path[0]) ? 1 : 3;

    private static int LastSeparator(ReadOnlySpan<char> path) => path.LastIndexOfAny('/', '\\');

    private static ReadOnlySpan<char> FileName(ReadOnlySpan<char> path)
    {
        int at = LastSeparator(path);
        return at < 0 ? path : path[(at + 1)..];
    }

    // With its dot; a leading dot is not an extension (`.gitignore` is a name)
    private static ReadOnlySpan<char> Extension(ReadOnlySpan<char> path)
    {
        ReadOnlySpan<char> name = FileName(path);
        int dot = name.LastIndexOf('.');
        return dot <= 0 ? default : name[dot..];
    }

    private static string PathOf(ulong* f, int word) => ForgeStrings.Span(Ref(f, word)).ToString();

    // The right one when it is absolute or the left is empty, else the two with one separator between
    private static ForgeInstruction* PathJoin(ForgeInstruction* ip, ulong* f)
    {
        string left = PathOf(f, ip->B), right = PathOf(f, ip->C);
        if (left.Length == 0 || IsAbsolute(right))
        {
            return Answer(ip, f, (ulong)Ref(f, ip->C));
        }

        if (right.Length == 0)
        {
            return Answer(ip, f, (ulong)Ref(f, ip->B));
        }

        return Answer(ip, f, IsSeparator(left[^1]) ? left + right : left + "/" + right);
    }

    // From the root, or from a Windows drive (a letter, a colon, a slash)
    private static ForgeInstruction* PathIsAbsolute(ForgeInstruction* ip, ulong* f) => Answer(ip, f, IsAbsolute(PathOf(f, ip->B)));

    // Everything after the last separator
    private static ForgeInstruction* PathFileName(ForgeInstruction* ip, ulong* f) => Answer(ip, f, FileName(PathOf(f, ip->B)));

    private static ForgeInstruction* PathExtension(ForgeInstruction* ip, ulong* f) => Answer(ip, f, Extension(PathOf(f, ip->B)));

    // The path with its extension taken off, where it is: `a/b.tar.gz` is `a/b.tar` (`Path.fileName` first for the name
    // alone)
    private static ForgeInstruction* PathWithoutExtension(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> path = PathOf(f, ip->B);
        return Answer(ip, f, path[..(path.Length - Extension(path).Length)]);
    }

    // Everything before the last separator: "" with none, "/" for one at the start
    private static ForgeInstruction* PathDirectory(ForgeInstruction* ip, ulong* f)
    {
        ReadOnlySpan<char> path = PathOf(f, ip->B);
        int at = LastSeparator(path);
        return Answer(ip, f, at < 0 ? string.Empty : at == 0 ? "/" : path[..at]);
    }

    // `a/./b/../c` is `a/c`: text only, never the disk. A `..` above the root has nowhere to go; one above a relative
    // path is kept, being part of the answer
    private static ForgeInstruction* PathNormalise(ForgeInstruction* ip, ulong* f)
    {
        if (Ref(f, ip->B) == null)
        {
            return Answer(ip, f, string.Empty);
        }

        string path = PathOf(f, ip->B).Replace('\\', '/');
        int root = RootLength(path);
        bool absolute = root > 0;
        var parts = new List<string>();
        foreach (string piece in path[root..].Split('/'))
        {
            if (piece.Length == 0 || piece == ".")
            {
                continue;
            }

            if (piece == "..")
            {
                if (parts.Count > 0 && parts[^1] != "..")
                {
                    parts.RemoveAt(parts.Count - 1);
                    continue;
                }

                if (absolute)
                {
                    continue;
                }
            }

            parts.Add(piece);
        }

        string joined = string.Join('/', parts);
        return Answer(ip, f, absolute ? path[..root] + joined : joined.Length == 0 ? "." : joined);
    }
}
