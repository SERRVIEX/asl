import { Math } from System;

let a = 1;
let f = 0.0;
for (let i = 0; i < 1_000_000; i++)
{
    a = (a * 1664525 + 1013904223) & 0x7fffffff;
    f = f + (a & 1023) * 0.5 - f * 0.001;
}
return (a + (int)Math.floor(f * 1000.0 + 0.5)).toString();
