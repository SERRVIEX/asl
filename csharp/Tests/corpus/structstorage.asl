module Example
{
    public struct Pair { public x: int; public y: int; }
    public struct Branch { public left: Pair; public right: Pair; }

    public class Program
    {
        public static function run(): long
        {
            let checksum = 0L;
            for (let pass = 0; pass < 64; pass++)
            {
                const values = new Branch[4096];
                values[pass].left.x = pass;
                values[pass].right.y = pass * 2;
                checksum += values.length + values[pass].left.x + values[pass].right.y;
            }
            return checksum;
        }
    }
}
