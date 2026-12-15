import { Math } from System;

let a: long = 1;
let f = 0.0;
for (let i = 0; i < 50_000_000; i++)
{
    a = (a * 1103515245 + 12345) & 0x7fffffff;
    f = f + (double)(a & 1023) * 0.5 - f * 0.001;
}
return (a + (long)Math.round(f * 1000.0)).toString();
