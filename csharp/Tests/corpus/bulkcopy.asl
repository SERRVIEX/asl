module Example
{
    public class Program
    {
        public static function run(): long
        {
            const values = new int[32768];
            for (let i = 0; i < values.length; i++) { values[i] = i * 3 - 7; }
            let checksum = 0L;
            for (let pass = 0; pass < 64; pass++)
            {
                const part = values.slice(pass, values.length - pass);
                const copied = part.concat(values);
                checksum += copied.length + copied[0] + copied[part.length - 1]
                    + copied[part.length] + copied[copied.length - 1];
            }
            return checksum;
        }
    }
}
