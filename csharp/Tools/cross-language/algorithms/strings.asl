let total = 0;
for (let i = 0; i < 100_000; i++)
{
    const a = "mob" + i + ":" + (i * 3) + "/" + "hp";
    const b = $"mob {i} hp {i % 100} at {i * 2},{i * 7}";
    total += a.length + b.length;
}
return total.toString();
