const limit = 200_000;
const composite = new byte[limit + 1];
for (let i = 2; i * i <= limit; i++)
{
    if (composite[i] != 0) continue;
    for (let j = i * i; j <= limit; j += i)
        composite[j] = 1;
}
let count = 0;
for (let i = 2; i <= limit; i++)
    if (composite[i] == 0) count++;
return count.toString();
