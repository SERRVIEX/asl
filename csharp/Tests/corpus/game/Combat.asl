module Game
{
    import { List } from System.Collections;
    import { Random, Math } from System;
    import { Exception } from System;

    // Something the game refuses to do. A real exception, so a caller decides what it means rather
    // than a sentinel value being mistaken for a result.
    public class RuleBroken extends Exception
    {
        public RuleBroken(message: string) { super(message); }
    }

    // One line of what happened, so a turn can be replayed and compared.
    public class Journal
    {
        private _lines: List<string>;
        public Journal() { self._lines = new List<string>(); }
        public function write(line: string) { self._lines.add(line); }
        public function count(): int { return self._lines.count(); }
        public function line(i: int): string { return self._lines[i]; }
        public function lines(): List<string> { return self._lines; }
    }

    // Who fights whom, and what it costs. Kept apart from the creatures so that neither Player nor
    // Guard has to know the rules - which is what lets a new creature be added without touching them.
    public class Combat
    {
        // Both sides swing once. The attacker goes first, so a killing blow ends it.
        public static function exchange(attacker: Creature, defender: Creature, random: Random, log: Journal)
        {
            if (!attacker.alive()) { throw new RuleBroken(attacker.name() + " is dead and cannot attack"); }

            const swing = attacker.attack() + random.range(0, 3);
            const taken = defender.hurt(swing);
            log.write(attacker.name() + " hits " + defender.name() + " for " + taken);

            if (!defender.alive())
            {
                log.write(defender.name() + " dies");
                return;
            }

            const back = defender.attack() + random.range(0, 3);
            const cost = attacker.hurt(back);
            log.write(defender.name() + " hits back for " + cost);
            if (!attacker.alive()) { log.write(attacker.name() + " dies"); }
        }
    }
}
