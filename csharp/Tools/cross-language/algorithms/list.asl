import { InvalidOperationException } from System;
import { List } from System.Collections;

const values = new List<int>();
let seed: long = 12345;
for (let i = 0; i < 1_000_000; i++)
{
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    values.add((int)(seed % 1_000_000));
}
values.sort();
let sum: long = 0;
let previous = -1;
const count = values.count();
for (let i = 0; i < count; i++)
{
    const value = values[i];
    if (value < previous) throw new InvalidOperationException("list out of order");
    sum += value;
    previous = value;
}
return sum.toString();
