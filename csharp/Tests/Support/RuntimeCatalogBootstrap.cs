namespace ASL.Tests.Support;

using System.Runtime.CompilerServices;

internal static class RuntimeCatalogBootstrap
{
    // Exercise the entire language/library suite through metadata-first loading, even when a test
    // compiles its input source before running it. The default preserves source-first coverage.
    [ModuleInitializer]
    internal static void Initialize()
    {
        if (Environment.GetEnvironmentVariable("ASL_TEST_RUNTIME_CATALOG") == "1")
            _ = StandardLibrary.Runtime;
    }
}
