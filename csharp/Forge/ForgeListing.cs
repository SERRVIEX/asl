#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

/// <summary>What Forge made of a script, for tools: each function's instructions, and what it could not lower.</summary>
public static class ForgeListing
{
    /// <summary>Every function lowered so far, with the instructions it was lowered to.</summary>
    /// <param name="script">A script on Forge.</param>
    /// <returns>Each function's name and listing.</returns>
    public static IEnumerable<(string Name, string Listing)> Of(ASLScript script)
        => script is ForgeScript forge ? forge.Lowered.Listings() : [];

    /// <summary>Every function of the script lowered (none run): those that could not be, and why.</summary>
    /// <param name="script">A script on Forge.</param>
    /// <returns>Each function that could not be lowered, and the reason.</returns>
    public static List<(string Function, string Reason)> Failures(ASLScript script)
    {
        var failures = new List<(string, string)>();
        if (script is ForgeScript forge)
        {
            foreach (Bytecode.BytecodeFunction function in script.Module.Functions)
            {
                if (forge.Lowered.Compile(function, out string? why) is null && why is not null)
                {
                    failures.Add((function.Name, why));
                }
            }
        }

        return failures;
    }
}
