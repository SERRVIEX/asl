namespace CrossLanguage;

// Public accessibility is needed by C# dynamic's runtime binder, as for ordinary dynamic user types.
public static class DynamicLookup
{
    public class First
    {
        public int value = 3;
        public int add(int n) => value + n;
    }
    public class Second
    {
        public int padding = 99;
        public int value = 7;
        public int add(int n) => value + n;
    }
    public static string Run()
    {
        dynamic[] values = [new First(), new Second()];
        long checksum = 0;
        for (int i = 0; i < 100000; i++)
        {
            dynamic item = values[i % 2];
            int field = item.value;
            int called = item.add(i);
            checksum += field + called;
        }
        return checksum.ToString();
    }
}
