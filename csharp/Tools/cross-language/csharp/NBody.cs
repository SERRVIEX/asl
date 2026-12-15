namespace CrossLanguage;

internal static class NBody
{
    private struct Body
    {
        public double x, y, z, vx, vy, vz, mass;
    }
    private const int Count = 5, Steps = 1000000;
    private static Body[] bodies = [];
    private static void Setup()
    {
        const double pi = 3.141592653589793;
        double solarMass = 4.0 * pi * pi;
        const double daysPerYear = 365.24;
        bodies = new Body[Count];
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

        double px = 0.0, py = 0.0, pz = 0.0;
        for (int i = 0; i < Count; i++)
        {
            px += bodies[i].vx * bodies[i].mass;
            py += bodies[i].vy * bodies[i].mass;
            pz += bodies[i].vz * bodies[i].mass;
        }
        bodies[0].vx = -px / solarMass;
        bodies[0].vy = -py / solarMass;
        bodies[0].vz = -pz / solarMass;
    }
    private static double Energy()
    {
        double total = 0.0;
        for (int i = 0; i < Count; i++)
        {
            total += 0.5 * bodies[i].mass *
                (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy + bodies[i].vz * bodies[i].vz);
            for (int j = i + 1; j < Count; j++)
            {
                double dx = bodies[i].x - bodies[j].x;
                double dy = bodies[i].y - bodies[j].y;
                double dz = bodies[i].z - bodies[j].z;
                total -= bodies[i].mass * bodies[j].mass / Math.Sqrt(dx * dx + dy * dy + dz * dz);
            }
        }
        return total;
    }
    private static void Advance(double step)
    {
        for (int i = 0; i < Count; i++)
        {
            for (int j = i + 1; j < Count; j++)
            {
                double dx = bodies[i].x - bodies[j].x;
                double dy = bodies[i].y - bodies[j].y;
                double dz = bodies[i].z - bodies[j].z;
                double square = dx * dx + dy * dy + dz * dz;
                double distance = Math.Sqrt(square);
                double magnitude = step / (square * distance);
                double takeI = bodies[j].mass * magnitude;
                double takeJ = bodies[i].mass * magnitude;
                bodies[i].vx -= dx * takeI;
                bodies[i].vy -= dy * takeI;
                bodies[i].vz -= dz * takeI;
                bodies[j].vx += dx * takeJ;
                bodies[j].vy += dy * takeJ;
                bodies[j].vz += dz * takeJ;
            }
        }
        for (int i = 0; i < Count; i++)
        {
            bodies[i].x += step * bodies[i].vx;
            bodies[i].y += step * bodies[i].vy;
            bodies[i].z += step * bodies[i].vz;
        }
    }
    public static string Run()
    {
        Setup();
        long before = (long)(Energy() * 1000000000.0);
        for (int step = 0; step < Steps; step++) Advance(0.01);
        long after = (long)(Energy() * 1000000000.0);
        return "steps=" + Steps + "\nenergy-before=" + before + "\nenergy-after=" + after + "\n";
    }
}
