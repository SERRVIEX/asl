const size = 320;
let total = 0;
for (let py = 0; py < size; py++)
{
    const y0 = (double)py * 2.0 / (double)size - 1.0;
    for (let px = 0; px < size; px++)
    {
        const x0 = (double)px * 3.0 / (double)size - 2.0;
        let x = 0.0;
        let y = 0.0;
        let step = 0;
        while (step < 50)
        {
            const xx = x * x;
            const yy = y * y;
            if (xx + yy > 4.0) break;
            y = 2.0 * x * y + y0;
            x = xx - yy + x0;
            step++;
        }
        total += step;
    }
}
return total.toString();
