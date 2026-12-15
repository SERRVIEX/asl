module Example
{
    import { Math } from System;

    // The five-body problem: the sun and the four gas giants, integrated for a million steps.
    //
    // Struct fields and `sqrt`, in an array of structs that is read and written in place - the shape a
    // game's particles or rigid bodies actually have. The energy is printed scaled to an integer,
    // because three languages format a double three ways and the arithmetic is what is being compared.

    public struct Body
    {
        public x: double;
        public y: double;
        public z: double;
        public vx: double;
        public vy: double;
        public vz: double;
        public mass: double;
    }

    public static class Program
    {
        private const count: int = 5;
        private const steps: int = 1000000;

        private static bodies: Body[];

        private static function setup()
        {
            const pi = 3.141592653589793;
            const solarMass = 4.0 * pi * pi;
            const daysPerYear = 365.24;

            bodies = new Body[count];

            bodies[0].x = 0.0; bodies[0].y = 0.0; bodies[0].z = 0.0;
            bodies[0].vx = 0.0; bodies[0].vy = 0.0; bodies[0].vz = 0.0;
            bodies[0].mass = solarMass;

            bodies[1].x = 4.84143144246472090;
            bodies[1].y = -1.16032004402742839;
            bodies[1].z = -0.103622044471123109;
            bodies[1].vx = 0.00166007664274403694 * daysPerYear;
            bodies[1].vy = 0.00769901118419740425 * daysPerYear;
            bodies[1].vz = -0.0000690460016972063023 * daysPerYear;
            bodies[1].mass = 0.000954791938424326609 * solarMass;

            bodies[2].x = 8.34336671824457987;
            bodies[2].y = 4.12479856412430479;
            bodies[2].z = -0.403523417114321381;
            bodies[2].vx = -0.00276742510726862411 * daysPerYear;
            bodies[2].vy = 0.00499852801234917238 * daysPerYear;
            bodies[2].vz = 0.0000230417297573763929 * daysPerYear;
            bodies[2].mass = 0.000285885980666130812 * solarMass;

            bodies[3].x = 12.8943695621391310;
            bodies[3].y = -15.1111514016986312;
            bodies[3].z = -0.223307578892655734;
            bodies[3].vx = 0.00296460137564761618 * daysPerYear;
            bodies[3].vy = 0.00237847173959480950 * daysPerYear;
            bodies[3].vz = -0.0000296589568540237556 * daysPerYear;
            bodies[3].mass = 0.0000436624404335156298 * solarMass;

            bodies[4].x = 15.3796971148509165;
            bodies[4].y = -25.9193146099879641;
            bodies[4].z = 0.179258772950371181;
            bodies[4].vx = 0.00268067772490389322 * daysPerYear;
            bodies[4].vy = 0.00162824170038242295 * daysPerYear;
            bodies[4].vz = -0.0000951592254519715870 * daysPerYear;
            bodies[4].mass = 0.0000515138902046611451 * solarMass;

            // The sun takes the momentum of everything else, so the system as a whole stays put.
            let px = 0.0;
            let py = 0.0;
            let pz = 0.0;
            for (let i = 0; i < count; i++)
            {
                px = px + bodies[i].vx * bodies[i].mass;
                py = py + bodies[i].vy * bodies[i].mass;
                pz = pz + bodies[i].vz * bodies[i].mass;
            }
            bodies[0].vx = -px / solarMass;
            bodies[0].vy = -py / solarMass;
            bodies[0].vz = -pz / solarMass;
        }

        private static function energy(): double
        {
            let total = 0.0;
            for (let i = 0; i < count; i++)
            {
                total = total + 0.5 * bodies[i].mass *
                        (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy +
                         bodies[i].vz * bodies[i].vz);
                for (let j = i + 1; j < count; j++)
                {
                    const dx = bodies[i].x - bodies[j].x;
                    const dy = bodies[i].y - bodies[j].y;
                    const dz = bodies[i].z - bodies[j].z;
                    total = total - bodies[i].mass * bodies[j].mass /
                            Math.sqrt(dx * dx + dy * dy + dz * dz);
                }
            }
            return total;
        }

        private static function advance(step: double)
        {
            for (let i = 0; i < count; i++)
            {
                for (let j = i + 1; j < count; j++)
                {
                    const dx = bodies[i].x - bodies[j].x;
                    const dy = bodies[i].y - bodies[j].y;
                    const dz = bodies[i].z - bodies[j].z;

                    const square = dx * dx + dy * dy + dz * dz;
                    const distance = Math.sqrt(square);
                    const magnitude = step / (square * distance);

                    const takeI = bodies[j].mass * magnitude;
                    const takeJ = bodies[i].mass * magnitude;

                    bodies[i].vx = bodies[i].vx - dx * takeI;
                    bodies[i].vy = bodies[i].vy - dy * takeI;
                    bodies[i].vz = bodies[i].vz - dz * takeI;
                    bodies[j].vx = bodies[j].vx + dx * takeJ;
                    bodies[j].vy = bodies[j].vy + dy * takeJ;
                    bodies[j].vz = bodies[j].vz + dz * takeJ;
                }
            }
            for (let i = 0; i < count; i++)
            {
                bodies[i].x = bodies[i].x + step * bodies[i].vx;
                bodies[i].y = bodies[i].y + step * bodies[i].vy;
                bodies[i].z = bodies[i].z + step * bodies[i].vz;
            }
        }

        public static function run(): string
        {
            setup();
            // Scaled to an integer, so three languages that print a double three ways still agree.
            const before: long = (long)(energy() * 1000000000.0);
            for (let step = 0; step < steps; step++) { advance(0.01); }
            const after: long = (long)(energy() * 1000000000.0);

            let text = "steps=" + steps + "\n";
            text = text + "energy-before=" + before + "\n";
            text = text + "energy-after=" + after + "\n";
            return text;
        }
    }
}
