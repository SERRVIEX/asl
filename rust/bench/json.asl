module Bench
{
    import { Platform } from System;

    // JSON stringify and parse of a mob-config-sized object, 100k times each
    public static class Program
    {
        public static function run(): string
        {
            const mob = { name: "zombie", hp: 100, speed: 3.5, damage: 7.5, hostile: true, drops: ["bone", "flesh", "coin"], spawn: { minY: 0, maxY: 64, light: 7 } };
            const start = Platform.unixMilliseconds();
            let total = 0;
            for (let i = 0; i < 100000; i++)
            {
                const text = JSON.stringify(mob);
                const back: any = JSON.parse(text);
                total = total + text.length + (int)back.hp + (int)back.spawn.maxY;
            }
            const ms = Platform.unixMilliseconds() - start;
            return "total=" + total + " ms=" + ms;
        }
    }
}
