module Example
{
    // The Mandelbrot set over a 1600 x 1600 window, fifty iterations deep.
    //
    // Nothing here allocates, nothing calls a library, and nothing touches a string until the end: the
    // whole run is `double` multiply, add and compare in a loop the interpreter dispatches a hundred
    // million times. Every other benchmark in this folder is integer work, so this is the one that says
    // what a float costs.

    public static class Program
    {
        private const size: int = 1600;
        private const limit: int = 50;

        public static function run(): string
        {
            let inside = 0;
            let checksum: long = 0;

            for (let py = 0; py < size; py++)
            {
                const y0 = (double)py * 2.0 / (double)size - 1.0;
                for (let px = 0; px < size; px++)
                {
                    const x0 = (double)px * 3.0 / (double)size - 2.0;

                    let x = 0.0;
                    let y = 0.0;
                    let step = 0;
                    while (step < limit)
                    {
                        const xx = x * x;
                        const yy = y * y;
                        if (xx + yy > 4.0) { break; }
                        y = 2.0 * x * y + y0;
                        x = xx - yy + x0;
                        step++;
                    }

                    if (step == limit) { inside++; }
                    checksum = (checksum * 31 + step) & 0xFFFFFFFFL;
                }
            }

            let text = "size=" + size + "x" + size + "\n";
            text = text + "inside=" + inside + "\n";
            text = text + "checksum=" + checksum + "\n";
            return text;
        }
    }
}
