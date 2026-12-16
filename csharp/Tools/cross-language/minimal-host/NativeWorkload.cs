// The control host also compiles NBody.cs without its SDK imports. Keep global
// imports here because the shared Protocol.cs also runs in C# 9 scripts.
global using System;
using System.Runtime.CompilerServices;
using CrossLanguage;

internal static class WorkloadFactory
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static IWorkload Create(string[] args) => args.Length == 1 && args[0] == "trivial"
        ? new Trivial() : args.Length == 1 && args[0] == "nbody"
        ? new Bodies() : throw new ArgumentException("expected trivial or nbody");

    private sealed class Trivial : IWorkload
    {
        [MethodImpl(MethodImplOptions.NoInlining)]
        public string Run()
        {
            long sum = 0;
            for (int i = 0; i < 1_000_000; i++) sum += i;
            return "sum=" + sum;
        }
        public void Dispose() { }
    }

    private sealed class Bodies : IWorkload
    {
        public string Run() => NBody.Run();
        public void Dispose() { }
    }
}
