module Example
{
    public class First
    {
        public value = 3;
        public function add(n: int): int { return self.value + n; }
    }

    public class Second
    {
        public padding = 99;
        public value = 7;
        public function add(n: int): int { return self.value + n; }
    }

    public class Program
    {
        public static function run(): long
        {
            const values: any[] = [new First(), new Second()];
            let checksum = 0L;
            for (let i = 0; i < 100000; i++)
            {
                const item = values[i % 2];
                const field: int = item.value;
                const called: int = item.add(i);
                checksum += field + called;
            }
            return checksum;
        }
    }
}
