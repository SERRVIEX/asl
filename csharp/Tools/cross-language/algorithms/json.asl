const mob = {
    name: "zombie", hp: 100, speed: 3.5, damage: 7.5, hostile: true,
    drops: ["bone", "flesh", "coin"], spawn: { minY: 0, maxY: 64, light: 7 }
};
let total = 0;
for (let i = 0; i < 100_000; i++)
{
    const text = JSON.stringify(mob);
    const back: any = JSON.parse(text);
    total += text.length + (int)back.hp + (int)back.spawn.maxY;
}
return total.toString();
