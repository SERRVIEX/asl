// The react-native-ble-plx API was reimplemented in ASL and adapted to host device services.
// Copyright 2016 Polidea, 2021 intent sp. z o.o. Licensed under Apache 2.0 (see LICENSE.md).

// Bluetooth Low Energy, as react-native-ble-plx has it: a BleManager scans, connects, discovers a device's services
// and characteristics, and reads, writes and monitors them (values in base64). Android, iOS and macOS (DeviceKit).
// app.json's plugins list "expo-ble" (the permissions, and iOS's words for them).
//
//     const manager = new BleManager();
//     manager.onStateChange(state => { if (state == State.PoweredOn) { scan(); } }, true);
//     manager.startDeviceScan(null, null, (error, device) => {
//         if (error != null) { return; }
//         if (device.name == "Heart") { manager.stopDeviceScan(); connect(device); }
//     });
//     const device = await (await manager.connectToDevice(id)).discoverAllServicesAndCharacteristics();
//     const sub = device.monitorCharacteristicForService("180d", "2a37", (error, c) => beat(c.value));
module Expo.Ble
{
    import { Bridge, Subscription, PermissionResponse, Permissions } from Expo;
    import { List } from System.Collections;
    import { Promise } from System;

    /** The Bluetooth adapter's state: what onStateChange and state() tell. */
    public static class State
    {
        /** Not known yet (the manager just started). */
        public static Unknown = "Unknown";
        /** Turning on or off. */
        public static Resetting = "Resetting";
        /** This device has no Bluetooth Low Energy. */
        public static Unsupported = "Unsupported";
        /** The app may not use Bluetooth: ask with requestPermissionsAsync. */
        public static Unauthorized = "Unauthorized";
        /** Bluetooth is off. */
        public static PoweredOff = "PoweredOff";
        /** Ready: scan and connect. */
        public static PoweredOn = "PoweredOn";
    }

    /** Android: how hard a scan looks (iOS has one way). */
    public static class ScanMode
    {
        /** Only what other apps' scans find. */
        public static Opportunistic = -1;
        /** Slow, saving battery (the default). */
        public static LowPower = 0;
        /** Between. */
        public static Balanced = 1;
        /** Fast, costing battery: while the person waits for a device. */
        public static LowLatency = 2;
    }

    /** How devices are looked for. */
    public type ScanOptions = {
        /** Each advertisement heard, not only a device's first (to follow its RSSI). */
        allowDuplicates?: bool,
        /** Android: how hard it looks, a ScanMode (LowPower by default). */
        scanMode?: int,
        /** Android's callback type (not used here). */
        callbackType?: int,
        /** Android: Bluetooth 4's advertisements only (not used here). */
        legacyScan?: bool,
    };

    /** How a device is connected. */
    public type ConnectionOptions = {
        /** Android: connect whenever it comes in range, rather than now. */
        autoConnect?: bool,
        /** Android: ask for this MTU as it connects (the bytes a packet holds; iOS settles its own). */
        requestMTU?: int,
        /** Give up after this many milliseconds (0: the system's own). */
        timeout?: int,
        /** Android's GATT cache refresh (not used here). */
        refreshGatt?: string,
    };

    /** What went wrong, as react-native-ble-plx tells it: its message, and `reason`. */
    public class BleError extends Exception
    {
        /** react-native-ble-plx's error code (0 here: the reason says it). */
        public errorCode: int;
        /** What went wrong. */
        public reason: string;

        /** @param message What went wrong. */
        public BleError(message: string) { super(message); self.reason = message; }
    }

    /**
     * A full lower-case UUID from a short one, as the system names services and characteristics.
     *
     * @param uuid A UUID: "180d", "0000180d" or the whole one.
     * @returns The whole one: "0000180d-0000-1000-8000-00805f9b34fb".
     */
    public function fullUUID(uuid: string): string
    {
        const lower = uuid.toLower();
        if (lower.length == 4) { return "0000" + lower + "-0000-1000-8000-00805f9b34fb"; }
        if (lower.length == 8) { return lower + "-0000-1000-8000-00805f9b34fb"; }
        return lower;
    }

    // ---- what the manager hands out ----

    /** A device seen in a scan, or connected: its advertisement, and what can be done with it (its methods call the manager). */
    public class Device
    {
        /** Its identifier: Android's address, iOS's UUID. What every manager call names it by. */
        public id: string;
        /** Its name, when it gives one. */
        public name: string;
        /** The name it advertises, when it does. */
        public localName: string;
        /** The signal's strength when last heard, in dBm (-30 near, -90 far). */
        public rssi: int?;
        /** The bytes a packet holds (23 until a larger one is settled). */
        public mtu: int = 23;
        /** Its maker's data from the advertisement, base64 (the maker's id first, little-endian). */
        public manufacturerData: string;
        /** Its services' advertised data, by service UUID, base64. */
        public serviceData: any;
        /** The services it advertises. */
        public serviceUUIDs: string[];
        /** Its transmit power, when advertised, in dBm. */
        public txPowerLevel: int?;
        /** Whether it takes connections, when known. */
        public isConnectable: bool?;
        private manager: BleManager;

        /**
         * @param manager The manager its calls go through.
         * @param data What the host told of it.
         */
        public Device(manager: BleManager, data: any)
        {
            self.manager = manager;
            self.id = data.id;
            self.name = data.name;
            self.localName = data.localName;
            self.mtu = data.mtu ?? 23;
            self.manufacturerData = data.manufacturerData;
            self.serviceData = data.serviceData;
            self.serviceUUIDs = data.serviceUUIDs;
            // A nullable number or flag set only when there is one, through a typed local (ASL does not yet put an any's
            // value, or its null, into an int? or a bool? field directly)
            if (data.rssi != null) { const rssi: int = data.rssi; self.rssi = rssi; }
            if (data.txPowerLevel != null) { const power: int = data.txPowerLevel; self.txPowerLevel = power; }
            if (data.isConnectable != null) { const connectable: bool = data.isConnectable; self.isConnectable = connectable; }
        }

        /**
         * Connects to it.
         *
         * @returns The device, connected.
         * @throws BleError When it could not connect.
         */
        public function connect(): Promise<Device> { return self.manager.connectToDevice(self.id, {}); }
        /**
         * Connects to it.
         *
         * @param options Auto-connect, an MTU, a timeout.
         * @returns The device, connected.
         * @throws BleError When it could not connect.
         */
        public function connect(options: ConnectionOptions): Promise<Device> { return self.manager.connectToDevice(self.id, options); }
        /**
         * Disconnects it.
         *
         * @returns The device.
         */
        public function cancelConnection(): Promise<Device> { return self.manager.cancelDeviceConnection(self.id); }
        /** @returns Whether it is connected now. */
        public function isConnected(): Promise<bool> { return self.manager.isDeviceConnected(self.id); }
        /**
         * Hears it disconnect.
         *
         * @param listener Hears an error when it was not asked to, null when it was.
         * @returns The subscription that stops it.
         */
        public function onDisconnected(listener: (error: BleError, device: Device) => void): Subscription { return self.manager.onDeviceDisconnected(self.id, listener); }
        /**
         * Discovers its services and their characteristics: needed before reading, writing or monitoring.
         *
         * @returns The device.
         * @example
         * const device = await (await manager.connectToDevice(id)).discoverAllServicesAndCharacteristics();
         */
        public function discoverAllServicesAndCharacteristics(): Promise<Device> { return self.manager.discoverAllServicesAndCharacteristicsForDevice(self.id); }
        /** @returns Its services (discovered first). */
        public function services(): Promise<Service[]> { return self.manager.servicesForDevice(self.id); }
        /**
         * @param serviceUUID The service.
         * @returns Its characteristics (discovered first).
         */
        public function characteristicsForService(serviceUUID: string): Promise<Characteristic[]> { return self.manager.characteristicsForDevice(self.id, serviceUUID); }
        /**
         * Reads the signal's strength now.
         *
         * @returns The device, its `rssi` set.
         */
        public function readRSSI(): Promise<Device> { return self.manager.readRSSIForDevice(self.id); }
        /**
         * Asks for a larger MTU (Android; iOS settles its own).
         *
         * @param mtu The bytes a packet should hold (up to 517).
         * @returns The device, its `mtu` as settled.
         */
        public function requestMTU(mtu: int): Promise<Device> { return self.manager.requestMTUForDevice(self.id, mtu); }

        /**
         * Reads a characteristic.
         *
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @returns The characteristic, its `value` (base64) read.
         */
        public function readCharacteristicForService(serviceUUID: string, characteristicUUID: string): Promise<Characteristic>
        {
            return self.manager.readCharacteristicForDevice(self.id, serviceUUID, characteristicUUID);
        }

        /**
         * Writes a characteristic, the device answering that it got it.
         *
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param valueBase64 The bytes, base64.
         * @returns The characteristic.
         */
        public function writeCharacteristicWithResponseForService(serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<Characteristic>
        {
            return self.manager.writeCharacteristicWithResponseForDevice(self.id, serviceUUID, characteristicUUID, valueBase64);
        }

        /**
         * Writes a characteristic without an answer: faster, unconfirmed.
         *
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param valueBase64 The bytes, base64.
         * @returns The characteristic.
         */
        public function writeCharacteristicWithoutResponseForService(serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<Characteristic>
        {
            return self.manager.writeCharacteristicWithoutResponseForDevice(self.id, serviceUUID, characteristicUUID, valueBase64);
        }

        /**
         * Hears each new value of a characteristic (its notifications or indications).
         *
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param listener Hears an error, or the characteristic with its new `value`.
         * @returns The subscription that stops it.
         */
        public function monitorCharacteristicForService(serviceUUID: string, characteristicUUID: string, listener: (error: BleError, characteristic: Characteristic) => void): Subscription
        {
            return self.manager.monitorCharacteristicForDevice(self.id, serviceUUID, characteristicUUID, listener);
        }
    }

    /** A device's service: a group of characteristics (its methods call the manager). */
    public class Service
    {
        /** Its UUID, whole and lower case. */
        public uuid: string;
        /** The device it is on. */
        public deviceID: string;
        /** Whether it is a primary service. */
        public isPrimary: bool;
        private manager: BleManager;

        /**
         * @param manager The manager its calls go through.
         * @param data What the host told of it.
         */
        public Service(manager: BleManager, data: any)
        {
            self.manager = manager;
            self.uuid = data.uuid;
            self.deviceID = data.deviceID;
            self.isPrimary = data.isPrimary ?? true;
        }

        /** @returns Its characteristics. */
        public function characteristics(): Promise<Characteristic[]> { return self.manager.characteristicsForDevice(self.deviceID, self.uuid); }

        /**
         * Reads one of its characteristics.
         *
         * @param characteristicUUID The characteristic.
         * @returns The characteristic, its `value` read.
         */
        public function readCharacteristic(characteristicUUID: string): Promise<Characteristic>
        {
            return self.manager.readCharacteristicForDevice(self.deviceID, self.uuid, characteristicUUID);
        }

        /**
         * Writes one of its characteristics, answered.
         *
         * @param characteristicUUID The characteristic.
         * @param valueBase64 The bytes, base64.
         * @returns The characteristic.
         */
        public function writeCharacteristicWithResponse(characteristicUUID: string, valueBase64: string): Promise<Characteristic>
        {
            return self.manager.writeCharacteristicWithResponseForDevice(self.deviceID, self.uuid, characteristicUUID, valueBase64);
        }

        /**
         * Hears each new value of one of its characteristics.
         *
         * @param characteristicUUID The characteristic.
         * @param listener Hears an error, or the characteristic with its new `value`.
         * @returns The subscription that stops it.
         */
        public function monitorCharacteristic(characteristicUUID: string, listener: (error: BleError, characteristic: Characteristic) => void): Subscription
        {
            return self.manager.monitorCharacteristicForDevice(self.deviceID, self.uuid, characteristicUUID, listener);
        }
    }

    /** A value on a device: read, written, or heard as it changes (its methods call the manager). */
    public class Characteristic
    {
        /** Its UUID, whole and lower case. */
        public uuid: string;
        /** Its service. */
        public serviceUUID: string;
        /** The device it is on. */
        public deviceID: string;
        /** Its value as last read or heard, base64; null before. */
        public value: string;
        /** Whether it can be read. */
        public isReadable: bool;
        /** Whether it can be written, answered. */
        public isWritableWithResponse: bool;
        /** Whether it can be written without an answer. */
        public isWritableWithoutResponse: bool;
        /** Whether it notifies its changes. */
        public isNotifiable: bool;
        /** Whether it indicates its changes (notifications the device confirms). */
        public isIndicatable: bool;
        /** Whether its changes are being heard now. */
        public isNotifying: bool;
        private manager: BleManager;

        /**
         * @param manager The manager its calls go through.
         * @param data What the host told of it.
         */
        public Characteristic(manager: BleManager, data: any)
        {
            self.manager = manager;
            self.uuid = data.uuid;
            self.serviceUUID = data.serviceUUID;
            self.deviceID = data.deviceID;
            self.value = data.value;
            self.isReadable = data.isReadable ?? false;
            self.isWritableWithResponse = data.isWritableWithResponse ?? false;
            self.isWritableWithoutResponse = data.isWritableWithoutResponse ?? false;
            self.isNotifiable = data.isNotifiable ?? false;
            self.isIndicatable = data.isIndicatable ?? false;
            self.isNotifying = data.isNotifying ?? false;
        }

        /**
         * Reads it.
         *
         * @returns It, its `value` read.
         */
        public function read(): Promise<Characteristic> { return self.manager.readCharacteristicForDevice(self.deviceID, self.serviceUUID, self.uuid); }

        /**
         * Writes it, answered.
         *
         * @param valueBase64 The bytes, base64.
         * @returns It.
         */
        public function writeWithResponse(valueBase64: string): Promise<Characteristic>
        {
            return self.manager.writeCharacteristicWithResponseForDevice(self.deviceID, self.serviceUUID, self.uuid, valueBase64);
        }

        /**
         * Writes it without an answer.
         *
         * @param valueBase64 The bytes, base64.
         * @returns It.
         */
        public function writeWithoutResponse(valueBase64: string): Promise<Characteristic>
        {
            return self.manager.writeCharacteristicWithoutResponseForDevice(self.deviceID, self.serviceUUID, self.uuid, valueBase64);
        }

        /**
         * Hears each new value.
         *
         * @param listener Hears an error, or it with its new `value`.
         * @returns The subscription that stops it.
         */
        public function monitor(listener: (error: BleError, characteristic: Characteristic) => void): Subscription
        {
            return self.manager.monitorCharacteristicForDevice(self.deviceID, self.serviceUUID, self.uuid, listener);
        }
    }

    // ---- the manager ----

    /**
     * Bluetooth Low Energy, as react-native-ble-plx's BleManager: one for the app.
     *
     * @example
     * const manager = new BleManager();
     * manager.onStateChange(state => { if (state == State.PoweredOn) { scan(); } }, true);
     */
    public class BleManager
    {
        private subscriptions = new List<Subscription>();
        private scan: Subscription = null;

        /** A manager. Make one for the app; `destroy()` it when done. */
        public BleManager() { }

        /** Stops its scan and every listener it made. */
        public function destroy()
        {
            self.stopDeviceScan();
            foreach (const each in self.subscriptions.toList()) { each.remove(); }
            self.subscriptions.clear();
        }

        // ---- the adapter ----

        /** @returns The adapter's state: a State value. */
        public async function state(): Promise<string>
        {
            const state: string = await Bridge.call("ble.state", null);
            return state;
        }

        /**
         * Hears each new state of the adapter.
         *
         * @param listener Hears the state.
         * @returns The subscription that stops it.
         */
        public function onStateChange(listener: (state: string) => void): Subscription { return self.onStateChange(listener, false); }

        /**
         * Hears each new state of the adapter.
         *
         * @param listener Hears the state.
         * @param emitCurrentState The state now first.
         * @returns The subscription that stops it.
         */
        public function onStateChange(listener: (state: string) => void, emitCurrentState: bool): Subscription
        {
            if (emitCurrentState) { self.state().then(s => { listener(s); return s; }); }
            return self.keep(Bridge.on("ble.state", (data: any) => { const s: string = data; listener(s); }));
        }

        /**
         * Asks for Bluetooth (Android's permissions; iOS's prompt).
         *
         * @returns The permission once the person chose.
         */
        public function requestPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("bluetooth", null); }
        /** @returns Bluetooth's permission now. */
        public function getPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("bluetooth"); }

        /**
         * Turning Bluetooth on is the person's to do (Android dropped it).
         *
         * @returns A promise that rejects.
         */
        public function enable(): Promise<BleManager> { return Promise.reject<BleManager>(new BleError("Turning Bluetooth on is the person's to do")); }
        /**
         * Turning Bluetooth off is the person's to do.
         *
         * @returns A promise that rejects.
         */
        public function disable(): Promise<BleManager> { return Promise.reject<BleManager>(new BleError("Turning Bluetooth off is the person's to do")); }

        // ---- scanning ----

        /**
         * Looks for devices until stopDeviceScan.
         *
         * @param uuids Only those advertising one of these services (short or whole); null for any.
         * @param options Duplicates, and Android's scan mode; null for the defaults.
         * @param listener Hears each device seen, or an error.
         * @returns True once it started.
         * @example
         * manager.startDeviceScan(["180d"], null, (error, device) => { if (error == null) { seen.add(device); } });
         */
        public async function startDeviceScan(uuids: string[], options: ScanOptions, listener: (error: BleError, device: Device) => void): Promise<bool>
        {
            self.stopDeviceScan();
            const wanted = new List<string>();
            if (uuids != null) { foreach (const uuid in uuids) { wanted.add(fullUUID(uuid)); } }
            self.scan = Bridge.on("ble.scan", (data: any) => { listener(null, new Device(self, data)); });
            try
            {
                await Bridge.call("ble.startScan", { uuids: wanted, allowDuplicates: options?.allowDuplicates ?? false, scanMode: options?.scanMode ?? ScanMode.LowPower });
            }
            catch (Exception e)
            {
                self.stopDeviceScan();
                listener(new BleError(e.message()), null);
            }
            return true;
        }

        /**
         * Stops looking.
         *
         * @returns True.
         */
        public function stopDeviceScan(): Promise<bool>
        {
            if (self.scan != null) { self.scan.remove(); self.scan = null; Bridge.send("ble.stopScan", null); }
            return Promise.resolve(true);
        }

        // ---- connecting ----

        /**
         * Connects to a device.
         *
         * @param deviceIdentifier Its id.
         * @returns It, connected.
         * @throws BleError When it could not connect.
         */
        public function connectToDevice(deviceIdentifier: string): Promise<Device> { return self.connectToDevice(deviceIdentifier, {}); }

        /**
         * Connects to a device.
         *
         * @param deviceIdentifier Its id.
         * @param options Auto-connect, an MTU, a timeout.
         * @returns It, connected.
         * @throws BleError When it could not connect.
         */
        public async function connectToDevice(deviceIdentifier: string, options: ConnectionOptions): Promise<Device>
        {
            const data = await self.ask("ble.connect", { id: deviceIdentifier, autoConnect: options.autoConnect ?? false, requestMTU: options.requestMTU ?? 0, timeout: options.timeout ?? 0 });
            return new Device(self, data);
        }

        /**
         * Disconnects a device.
         *
         * @param deviceIdentifier Its id.
         * @returns It.
         */
        public async function cancelDeviceConnection(deviceIdentifier: string): Promise<Device>
        {
            const data = await self.ask("ble.disconnect", { id: deviceIdentifier });
            return new Device(self, data);
        }

        /**
         * @param deviceIdentifier Its id.
         * @returns Whether it is connected.
         */
        public async function isDeviceConnected(deviceIdentifier: string): Promise<bool>
        {
            const connected: bool = await self.ask("ble.isConnected", { id: deviceIdentifier });
            return connected;
        }

        /**
         * Hears a device disconnect.
         *
         * @param deviceIdentifier Its id.
         * @param listener Hears an error when it was not asked to, null when it was, and the device.
         * @returns The subscription that stops it.
         */
        public function onDeviceDisconnected(deviceIdentifier: string, listener: (error: BleError, device: Device) => void): Subscription
        {
            return self.keep(Bridge.on("ble.disconnected", (data: any) => {
                if (data.id != deviceIdentifier) { return; }
                const error: BleError = data.error != null ? new BleError("" + data.error) : null;
                listener(error, new Device(self, { id: deviceIdentifier }));
            }));
        }

        /**
         * The devices known by id.
         *
         * @param deviceIdentifiers Their ids.
         * @returns The ones known.
         */
        public async function devices(deviceIdentifiers: string[]): Promise<Device[]>
        {
            const all: any[] = await self.ask("ble.devices", { ids: deviceIdentifiers });
            return self.devicesOf(all);
        }

        /**
         * The devices connected that offer one of the services.
         *
         * @param serviceUUIDs The services.
         * @returns The devices.
         */
        public async function connectedDevices(serviceUUIDs: string[]): Promise<Device[]>
        {
            const uuids = new List<string>();
            foreach (const uuid in serviceUUIDs) { uuids.add(fullUUID(uuid)); }
            const all: any[] = await self.ask("ble.connectedDevices", { uuids });
            return self.devicesOf(all);
        }

        // ---- services and characteristics ----

        /**
         * Discovers a device's services and characteristics.
         *
         * @param deviceIdentifier Its id.
         * @returns It.
         */
        public async function discoverAllServicesAndCharacteristicsForDevice(deviceIdentifier: string): Promise<Device>
        {
            const data = await self.ask("ble.discover", { id: deviceIdentifier });
            return new Device(self, data);
        }

        /**
         * @param deviceIdentifier Its id.
         * @returns Its services.
         */
        public async function servicesForDevice(deviceIdentifier: string): Promise<Service[]>
        {
            const all: any[] = await self.ask("ble.services", { id: deviceIdentifier });
            const made = new List<Service>();
            foreach (const each in all) { made.add(new Service(self, each)); }
            return made.toArray();
        }

        /**
         * @param deviceIdentifier Its id.
         * @param serviceUUID The service.
         * @returns The service's characteristics.
         */
        public async function characteristicsForDevice(deviceIdentifier: string, serviceUUID: string): Promise<Characteristic[]>
        {
            const all: any[] = await self.ask("ble.characteristics", { id: deviceIdentifier, service: fullUUID(serviceUUID) });
            const made = new List<Characteristic>();
            foreach (const each in all) { made.add(new Characteristic(self, each)); }
            return made.toArray();
        }

        /**
         * Reads a characteristic.
         *
         * @param deviceIdentifier The device's id.
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @returns The characteristic, its `value` (base64) read.
         * @throws BleError When it could not be read.
         */
        public async function readCharacteristicForDevice(deviceIdentifier: string, serviceUUID: string, characteristicUUID: string): Promise<Characteristic>
        {
            const data = await self.ask("ble.read", { id: deviceIdentifier, service: fullUUID(serviceUUID), characteristic: fullUUID(characteristicUUID) });
            return new Characteristic(self, data);
        }

        /**
         * Writes a characteristic, answered.
         *
         * @param deviceIdentifier The device's id.
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param valueBase64 The bytes, base64.
         * @returns The characteristic.
         * @throws BleError When it could not be written.
         */
        public async function writeCharacteristicWithResponseForDevice(deviceIdentifier: string, serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<Characteristic>
        {
            const data = await self.ask("ble.write", { id: deviceIdentifier, service: fullUUID(serviceUUID), characteristic: fullUUID(characteristicUUID), value: valueBase64, withResponse: true });
            return new Characteristic(self, data);
        }

        /**
         * Writes a characteristic without an answer.
         *
         * @param deviceIdentifier The device's id.
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param valueBase64 The bytes, base64.
         * @returns The characteristic.
         */
        public async function writeCharacteristicWithoutResponseForDevice(deviceIdentifier: string, serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<Characteristic>
        {
            const data = await self.ask("ble.write", { id: deviceIdentifier, service: fullUUID(serviceUUID), characteristic: fullUUID(characteristicUUID), value: valueBase64, withResponse: false });
            return new Characteristic(self, data);
        }

        /**
         * Hears each new value of a characteristic.
         *
         * @param deviceIdentifier The device's id.
         * @param serviceUUID Its service.
         * @param characteristicUUID The characteristic.
         * @param listener Hears an error, or the characteristic with its new `value`.
         * @returns The subscription that stops it (and the notifications).
         */
        public function monitorCharacteristicForDevice(deviceIdentifier: string, serviceUUID: string, characteristicUUID: string,
            listener: (error: BleError, characteristic: Characteristic) => void): Subscription
        {
            const service = fullUUID(serviceUUID);
            const characteristic = fullUUID(characteristicUUID);
            const heard = Bridge.on("ble.value", (data: any) => {
                if (data.deviceID == deviceIdentifier && data.serviceUUID == service && data.uuid == characteristic) { listener(null, new Characteristic(self, data)); }
            });
            const args = { id: deviceIdentifier, service, characteristic };
            Bridge.call("ble.monitor", args).catch(e => { listener(new BleError(e.message()), null); return null; });
            return self.keep(new Subscription(() => { heard.remove(); Bridge.send("ble.unmonitor", args); }));
        }

        // ---- the link ----

        /**
         * Reads a device's signal strength.
         *
         * @param deviceIdentifier Its id.
         * @returns It, its `rssi` set.
         */
        public async function readRSSIForDevice(deviceIdentifier: string): Promise<Device>
        {
            const data = await self.ask("ble.rssi", { id: deviceIdentifier });
            return new Device(self, data);
        }

        /**
         * Asks for a larger MTU (Android; iOS settles its own).
         *
         * @param deviceIdentifier Its id.
         * @param mtu The bytes a packet should hold.
         * @returns It, its `mtu` as settled.
         */
        public async function requestMTUForDevice(deviceIdentifier: string, mtu: int): Promise<Device>
        {
            const data = await self.ask("ble.mtu", { id: deviceIdentifier, mtu });
            return new Device(self, data);
        }

        private function devicesOf(all: any[]): Device[]
        {
            const made = new List<Device>();
            foreach (const each in all) { made.add(new Device(self, each)); }
            return made.toArray();
        }

        // A call whose failure is a BleError
        private async function ask(method: string, args: any): Promise<any>
        {
            try { return await Bridge.call(method, args); }
            catch (Exception e) { throw new BleError(e.message()); }
        }

        private function keep(subscription: Subscription): Subscription
        {
            self.subscriptions.add(subscription);
            return subscription;
        }
    }
}
