module Example
{
    public class Program
    {
        public static function run(): long
        {
            const values = new int[65536];
            let checksum = 0L;
            for (let pass = 0; pass < 256; pass++)
            {
                values.fill(pass);
                checksum += values[0] + values[values.length - 1];
            }
            return checksum;
        }
    }
}
