#nullable enable
using System;
using System.Collections.Generic;
using System.IO;

namespace ASL;

using ASL.Runtime;

/// <summary>How a script is built.</summary>
public sealed class ASLOptions
{
    /// <summary>Whether the standard library (System and the rest) is compiled with it. On by default.</summary>
    public bool StandardLibrary { get; init; } = true;

    /// <summary>Whether each function's Forge lowering is kept as text, for <c>ForgeListing</c> and tools.
    /// Off by default: it is memory every script would hold for nothing.</summary>
    public bool Listings { get; init; }

    /// <summary>Whether the script keeps its bytecode once Forge has lowered it, for tools that print
    /// it (a dump); <see cref="ASL.AOT.ForgeAOT"/> reads the lowering and does not need it. Off by default: a
    /// script lowers everything it reaches when it is made and lets the bytecode go, which is most of the
    /// memory a script would otherwise hold.</summary>
    public bool KeepBytecode { get; init; }

    /// <summary>The most memory the script may hold, in bytes: 512 MB unless set; 0 for no limit of its
    /// own (the runtime's, <see cref="ASLRuntime.MemoryLimit"/>, still holds). Past it the script is
    /// stopped with an <see cref="ASLLimitException"/>.</summary>
    public long MemoryLimit { get; init; } = 512L << 20;

    /// <summary>How long one call into the script may run: 10 seconds unless set; zero for no limit.
    /// Past it the script is stopped with an <see cref="ASLLimitException"/> — a loop that never ends
    /// stops the script, not the game.</summary>
    public TimeSpan TimeLimit { get; init; } = TimeSpan.FromSeconds(10);

    /// <summary>The host's types the script may use: declared to the script and bound to it.</summary>
    public ForeignRegistry? Foreign { get; init; }

    /// <summary>What the script's file is called, in what the compiler reports.</summary>
    public string FileName { get; init; } = "script.asl";

    /// <summary>More of the script's files, compiled with it.</summary>
    public IReadOnlyList<SourceFile> Sources { get; init; } = [];

    /// <summary>Where what the script prints goes; the console when not set.</summary>
    public TextWriter? Output { get; init; }

    /// <summary>The domains this script's <c>fetch</c> may reach; <see cref="ASLRuntime.ApprovedDomains"/> when
    /// not set. A request anywhere else, or a redirect there, is refused and the fetch rejects.</summary>
    public ASLDomains? ApprovedDomains { get; init; }

    /// <summary>The host the script is compiled for and loaded by: its API files (compiled beside the script), the
    /// natives it provides and the names it refuses (<see cref="Image.ASLXHost"/>). Null: no API files, any native
    /// taken as provided, nothing refused.</summary>
    public Image.ASLXHost? Host { get; init; }

    /// <summary>Whether a compiled file leaves out what only a debugger reads (positions, parameter and block names).</summary>
    public bool Strip { get; init; }

    /// <summary>Where compiled files are kept between runs (null: compiled in memory every time).</summary>
    public Image.ASLXCache? Cache { get; init; }
}
