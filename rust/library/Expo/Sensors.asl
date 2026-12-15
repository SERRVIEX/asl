// Expo's expo-sensors: the accelerometer (in g), the gyroscope (rad/s), the magnetometer (µT) and DeviceMotion (the
// phone's motion and how it is held), each told to listeners every interval. Phones and tablets only: elsewhere
// isAvailableAsync is false and listeners hear nothing. app.json's plugins must list "expo-sensors" (Android reads a
// sensor only when the project switches it on).
//
//     Accelerometer.setUpdateInterval(100);
//     const sub = Accelerometer.addListener(m => tilt.set(m.x));
//     ...
//     sub.remove();
module Expo.Sensors
{
    import { Bridge, Subscription, PermissionResponse, Permissions } from Expo;
    import { List } from System.Collections;
    import { Promise } from System;

    /** A reading on three axes, as the device is held upright facing you. */
    public type ThreeAxisMeasurement = {
        /** Along the screen's width, to the right. */
        x: double,
        /** Along the screen's height, upwards. */
        y: double,
        /** Out of the screen, towards you. */
        z: double,
        /** When it was read, in seconds. */
        timestamp: double,
    };

    /** The accelerometer's reading, in g (9.81 m/s²): about `z: -1` lying flat face up. */
    public type AccelerometerMeasurement = ThreeAxisMeasurement;

    /** The gyroscope's reading: how fast the device turns about each axis, in radians a second. */
    public type GyroscopeMeasurement = ThreeAxisMeasurement;

    /** The magnetometer's reading: the magnetic field along each axis, in microtesla. */
    public type MagnetometerMeasurement = ThreeAxisMeasurement;

    /** A rotation: `alpha` about z, `beta` about x, `gamma` about y. */
    public type RotationMeasurement = {
        /** About the axis out of the screen. */
        alpha: double,
        /** About the axis along the screen's width. */
        beta: double,
        /** About the axis along the screen's height. */
        gamma: double,
        /** When it was read, in seconds. */
        timestamp: double,
    };

    /** The device's motion and how it is held. */
    public type DeviceMotionMeasurement = {
        /** How it speeds up, gravity left out, in m/s². */
        acceleration: ThreeAxisMeasurement,
        /** How it speeds up, gravity included, in m/s². */
        accelerationIncludingGravity: ThreeAxisMeasurement,
        /** How it is turned, in radians. */
        rotation: RotationMeasurement,
        /** How fast it turns, in degrees a second. */
        rotationRate: RotationMeasurement,
        /** The screen's orientation: 0 upright, 90 or -90 sideways, 180 upside down. */
        orientation: int,
        /** How often it is read, in ms. */
        interval: double,
    };

    /**
     * One sensor: its listeners hear it every interval while any listen (Expo's `Accelerometer`, `Gyroscope`...).
     *
     * @example
     * Accelerometer.setUpdateInterval(100);
     * const sub = Accelerometer.addListener(m => tilt.set(m.x));
     */
    public class SensorModule
    {
        private name: string;
        private interval: double = 100.0;
        private watch: int = 0;
        private feed: Subscription = null;
        private listeners = new List<(data: any) => void>();

        /** @param name The sensor: "accelerometer", "gyroscope", "magnetometer" or "deviceMotion". */
        public SensorModule(name: string) { self.name = name; }

        /**
         * Starts hearing the sensor.
         *
         * @param listener Hears each reading (a ThreeAxisMeasurement, or a DeviceMotionMeasurement).
         * @returns The subscription that stops it.
         */
        public function addListener(listener: (data: any) => void): Subscription
        {
            self.listeners.add(listener);
            if (self.listeners.count() == 1) { self.start(); }
            return new Subscription(() => {
                self.listeners.remove(listener);
                if (self.listeners.count() == 0) { self.stop(); }
            });
        }

        /** Stops every listener. */
        public function removeAllListeners()
        {
            self.listeners.clear();
            self.stop();
        }

        /** @returns Whether anything listens. */
        public function hasListeners(): bool { return self.listeners.count() > 0; }

        /** @returns How many listen. */
        public function getListenerCount(): int { return self.listeners.count(); }

        /**
         * How often listeners hear it.
         *
         * @param intervalMs Milliseconds between readings (16 at least).
         */
        public function setUpdateInterval(intervalMs: double)
        {
            self.interval = intervalMs;
            if (self.watch != 0) { Bridge.send("sensors.interval", { id: self.watch, interval: intervalMs }); }
        }

        /**
         * Whether this device has the sensor: phones and tablets do.
         *
         * @returns True when it can be read.
         */
        public async function isAvailableAsync(): Promise<bool>
        {
            const available: bool = await Bridge.call("sensors.available", { sensor: self.name });
            return available;
        }

        /** @returns The motion permission (granted: the sensors ask nothing). */
        public function getPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("motion"); }

        /** @returns The motion permission (granted: the sensors ask nothing). */
        public function requestPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("motion", null); }

        private async function start()
        {
            const id: int = await Bridge.call("sensors.watch", { sensor: self.name, interval: self.interval });
            if (self.listeners.count() == 0) { Bridge.send("sensors.unwatch", { id }); return; }
            self.watch = id;
            self.feed = Bridge.on("sensor:" + id, (data: any) => {
                foreach (const listener in self.listeners.toList()) { listener(data); }
            });
        }

        private function stop()
        {
            if (self.watch == 0) { return; }
            Bridge.send("sensors.unwatch", { id: self.watch });
            self.watch = 0;
            if (self.feed != null) { self.feed.remove(); self.feed = null; }
        }
    }

    /** The accelerometer: how the device speeds up, in g, gravity included. */
    public Accelerometer = new SensorModule("accelerometer");

    /** The gyroscope: how fast the device turns, in radians a second. */
    public Gyroscope = new SensorModule("gyroscope");

    /** The magnetometer: the magnetic field, in microtesla. */
    public Magnetometer = new SensorModule("magnetometer");

    /** The device's motion and how it is held: DeviceMotionMeasurement. */
    public DeviceMotion = new SensorModule("deviceMotion");

    /** Standard gravity, in m/s² (Expo's DeviceMotion.Gravity). */
    public GRAVITY = 9.80665;
}
