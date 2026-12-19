// Completion test: put the cursor at the end of a line marked TRY, type the dot or letters, press Ctrl+Space.
import { Debug } from System.Diagnostics;
import { Shop, Item } from Game.Shop;
import { List } from System.Collections;
import { useCallback } from React.Hooks;

const items = new List<Item>();
items.add(new Item("sword", 10));
const name = "ada";
const health = 3.5;

Debug.log(string.format("{0} has {1:0.0} hp", name, health));
Debug.log(@"C:\saves\" + name);
Debug.log($@"{name} at C:\games");

// TRY: each line below, after the dot or the letters

// name.            -> length, padStart, toUpper, substring...
// items.           -> add, map, filter, count...
// items[0].        -> name, cost, label (not secret)
// int.             -> parse, tryParse, maxValue
// string.          -> format, join, padLeft...
// Shop.            -> price (not discount: internal to Game)
// Debug.           -> log, warn, error, assert
// ite              -> items first
// useSt            -> useState, adds its import at the top
// Mat              -> Math
// new Ite          -> Item(...)

interface IAttack
{
    function Attack();
}

class Enemy implements IAttack
{
    public health = 10;
    public damage = 2;
    public xpDrop = 10;

    public function Attack()
    {
        let a = 23;
        const hehe = TOML.parse(string.format("{0} {1}", 1, 2));
        Debug.log("test" + a + hehe);
    }

    public function Test()
    {
        useCallback(() => {

        }, []);

    }

    public function ToString()
    {
        let b = "asd";
    }
}

function total(): int
{
    const bonus = 5;
    let sum = 0;

    let enemy = new Enemy();
    enemy.health = 20;
    enemy.damage = 5;
    enemy.xpDrop = 25;

    let enemies : List<Enemy> = new List<Enemy>();
    enemies.add(enemy);

    return sum + bonus;
}

Debug.log(total());
