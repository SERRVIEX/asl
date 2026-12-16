global using System;

// Intentionally no timing, JSON, hashing, reflection, GC or memory APIs in this child.
// The parent measures it while it is waiting on these plain-text boundaries.
internal interface IWorkload : IDisposable
{
    string Run();
}

internal static class Program
{
    public static int Main(string[] args)
    {
        Console.WriteLine("READY");
        IWorkload? workload = null;
        try
        {
            string? command;
            while ((command = Console.ReadLine()) != null)
            {
                switch (command)
                {
                    case "load":
                        if (workload != null) throw new InvalidOperationException("already loaded");
                        workload = WorkloadFactory.Create(args);
                        Console.WriteLine("LOADED");
                        break;
                    case "run":
                        string result = (workload ?? throw new InvalidOperationException("not loaded")).Run();
                        Console.WriteLine("RESULT");
                        Console.Write(result);
                        if (!result.EndsWith("\n", StringComparison.Ordinal)) Console.WriteLine();
                        Console.WriteLine("END");
                        break;
                    case "dispose":
                        workload?.Dispose();
                        workload = null;
                        Console.WriteLine("DISPOSED");
                        break;
                    case "exit":
                        return 0;
                    default:
                        throw new ArgumentException("unknown command: " + command);
                }
            }
            return 0;
        }
        finally
        {
            workload?.Dispose();
        }
    }
}
