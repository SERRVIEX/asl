using System;
using System.IO;
using System.Runtime.CompilerServices;
using ASL;

internal static class WorkloadFactory
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static IWorkload Create(string[] args)
    {
        if (args.Length != 1) throw new ArgumentException("expected an ASLX image path");
        return new ImageWorkload(args[0]);
    }

    private sealed class ImageWorkload : IWorkload
    {
        private readonly ASLScript script;
        public ImageWorkload(string path)
        {
            script = ASLScript.Load(File.ReadAllBytes(path), new ASLOptions
            {
                FileName = Path.GetFileNameWithoutExtension(path) + ".asl",
                KeepBytecode = false, ApprovedDomains = ASLDomains.Any,
                MemoryLimit = 512L << 20, TimeLimit = TimeSpan.FromMinutes(2),
            });
            script.Prepare();
        }
        public string Run()
        {
            object? result = script.RunUntilSettled(script.Run());
            return result as string ?? result?.ToString() ?? "";
        }
        public void Dispose() => script.Dispose();
    }
}
