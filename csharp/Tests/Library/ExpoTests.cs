using System.Text.Json.Nodes;

namespace ASL.Tests.Library;

/// <summary>The Expo modules as a script sees them: each call reaches the host as a request ({ op: "expo", id, method,
/// args }), its answer settles the promise, and the host's events reach the listeners. The test is the host.</summary>
public class ExpoTests
{
    private const string Source = """
module Example
{
    import { Bridge, PermissionResponse } from Expo;
    import { Screens } from React;
    import { scheduleNotificationAsync, setNotificationHandler, addNotificationResponseReceivedListener, getAllScheduledNotificationsAsync,
        setNotificationChannelAsync, AndroidImportance, SchedulableTriggerInputTypes, getPermissionsAsync, Notification } from Expo.Notifications;
    import { impactAsync, notificationAsync, ImpactFeedbackStyle, NotificationFeedbackType } from Expo.Haptics;
    import { Accelerometer } from Expo.Sensors;
    import { Subscription } from Expo;
    import { Promise } from System;

    public class Log { public static text: string = ""; public static function add(s: string) { Log.text = Log.text + s + "\n"; } }

    public class Program
    {
        public static sub: Subscription = null;

        public static function start()
        {
            scheduleNotificationAsync({ identifier: "harvest", content: { title: "Crops", body: "Ready" }, trigger: 60 })
                .then(id => { Log.add("scheduled " + id); return id; });
            scheduleNotificationAsync({ content: { title: "Daily" }, trigger: { type: SchedulableTriggerInputTypes.DAILY, hour: 9, minute: 30 } })
                .then(id => { Log.add("daily made an id: " + (id.length > 10)); return id; });
            scheduleNotificationAsync({ content: { title: "Broken" }, trigger: { type: "never" } })
                .then(id => { Log.add("wrong"); return id; })
                .catch(e => { Log.add("rejected: " + e.message()); return ""; });
            getPermissionsAsync().then(p => { Log.add("permission " + p.status + " granted=" + p.granted); return p; });
            setNotificationChannelAsync("farm", { name: "Farm", importance: AndroidImportance.HIGH });
            setNotificationHandler({ handleNotification: (n: Notification) => {
                Log.add("handling " + n.request.identifier);
                return Promise.resolve<any>({ shouldShowBanner: true, shouldShowList: true, shouldPlaySound: false, shouldSetBadge: false });
            } });
            addNotificationResponseReceivedListener(r => { Log.add("tapped " + r.notification.request.identifier + " " + r.actionIdentifier); });
            impactAsync(ImpactFeedbackStyle.Heavy);
            notificationAsync(NotificationFeedbackType.Warning);
            Program.sub = Accelerometer.addListener((m: any) => { Log.add("x " + m.x); });
        }

        public static function stop() { Program.sub.remove(); }

        public static function log(): string { return Log.text; }

        // The host's way in, as a host's glue has it
        public static function requests(): string { return Screens.takeRequests(); }
        public static function answer(id: int, json: string, error: string) { Bridge.answer(id, json, error); }
        public static function emit(name: string, json: string) { Bridge.emit(name, json); }
    }
}
""";

    [Fact]
    public void CallsReachTheHostAndAnswersSettleThem()
    {
        using ASLScript script = ASLScript.Forge(Source, new ASLOptions { FileName = "expo.asl" });
        script.Call("Example.Program.start");
        script.RunEventLoop();

        var calls = new Dictionary<string, JsonObject>();
        foreach (JsonObject call in Requests(script))
        {
            string method = call["method"]!.ToString();
            calls[method + (method == "notifications.schedule" ? ":" + call["args"]!["request"]!["content"]!["title"] : "")] = call;
        }

        // A number of seconds is a time interval; a request without an identifier is given one
        JsonObject harvest = calls["notifications.schedule:Crops"];
        Assert.Equal("harvest", harvest["args"]!["request"]!["identifier"]!.ToString());
        Assert.Equal("timeInterval", harvest["args"]!["request"]!["trigger"]!["type"]!.ToString());
        Assert.Equal(60, harvest["args"]!["request"]!["trigger"]!["seconds"]!.GetValue<int>());
        Assert.Equal("daily", calls["notifications.schedule:Daily"]["args"]!["request"]!["trigger"]!["type"]!.ToString());

        // Expo's importance is Android's plus 2
        Assert.Equal(4, calls["notifications.setChannel"]["args"]!["channel"]!["importance"]!.GetValue<int>());
        Assert.Equal("farm", calls["notifications.setChannel"]["args"]!["channel"]!["id"]!.ToString());
        Assert.True(calls["notifications.setHandler"]["args"]!["has"]!.GetValue<bool>());
        Assert.True(calls.ContainsKey("haptics.feel"));
        Assert.Equal("accelerometer", calls["sensors.watch"]["args"]!["sensor"]!.ToString());

        Answer(script, calls["notifications.schedule:Crops"], "{\"identifier\":\"harvest\"}");
        string dailyId = calls["notifications.schedule:Daily"]["args"]!["request"]!["identifier"]!.ToString();
        Answer(script, calls["notifications.schedule:Daily"], "{\"identifier\":\"" + dailyId + "\"}");
        Answer(script, calls["notifications.schedule:Broken"], "null", "'never' is not a trigger");
        Answer(script, calls["permissions.get"], "{\"status\":\"undetermined\",\"granted\":false,\"canAskAgain\":true,\"expires\":\"never\"}");
        Answer(script, calls["sensors.watch"], "7");

        // The host's events: a notification in front (the handler decides), a tap, a sensor's reading
        string notification = "{\"date\":1,\"request\":{\"identifier\":\"harvest\",\"content\":{\"title\":\"Crops\"},\"trigger\":null}}";
        script.Call("Example.Program.emit", "notification_received", notification);
        script.Call("Example.Program.emit", "notification_response", "{\"notification\":" + notification + ",\"actionIdentifier\":\"expo.modules.notifications.actions.DEFAULT\"}");
        script.Call("Example.Program.emit", "sensor:7", "{\"x\":0.5,\"y\":0,\"z\":-1,\"timestamp\":2}");
        script.RunEventLoop();

        var after = Requests(script).ToList();
        JsonObject present = after.Single(c => c["method"]!.ToString() == "notifications.present");
        Assert.Equal("harvest", present["args"]!["identifier"]!.ToString());
        Assert.True(present["args"]!["behavior"]!["shouldShowBanner"]!.GetValue<bool>());

        script.Call("Example.Program.stop");
        script.RunEventLoop();
        Assert.Contains(Requests(script), c => c["method"]!.ToString() == "sensors.unwatch" && c["args"]!["id"]!.GetValue<int>() == 7);

        Assert.Equal("""
            scheduled harvest
            daily made an id: true
            rejected: 'never' is not a trigger
            permission undetermined granted=false
            handling harvest
            tapped harvest expo.modules.notifications.actions.DEFAULT
            x 0.5
            """.ReplaceLineEndings("\n"), script.Call<string>("Example.Program.log").ReplaceLineEndings("\n").TrimEnd());
    }

    private const string FilesSource = """
module Files
{
    import { Bridge } from Expo;
    import { Screens } from React;
    import { launchImageLibraryAsync, MediaTypeOptions } from Expo.ImagePicker;
    import { getDocumentAsync } from Expo.DocumentPicker;
    import { uploadAsync, readAsStringAsync, documentDirectory, setDirectories, FileSystemUploadType, EncodingType } from Expo.FileSystem;
    import { requestTrackingPermissionsAsync, getAdvertisingId } from Expo.TrackingTransparency;

    public class Program
    {
        public static log: string = "";

        public static function start()
        {
            setDirectories("file:///data/documents/", "file:///data/cache/");
            launchImageLibraryAsync({ mediaTypes: MediaTypeOptions.All, allowsEditing: true, aspect: [1, 1], quality: 0.5 })
                .then(r => { Program.log = Program.log + "picked " + r.assets[0].uri + " " + r.assets[0].width + "\n"; return r; });
            getDocumentAsync({ type: "application/pdf" }).then(r => { Program.log = Program.log + "documents canceled " + r.canceled + "\n"; return r; });
            uploadAsync("https://api.example.com/avatar", "file:///data/cache/a.jpg", { uploadType: FileSystemUploadType.MULTIPART, fieldName: "avatar" })
                .then(r => { Program.log = Program.log + "uploaded " + r.status + " " + r.body + "\n"; return r; });
            readAsStringAsync(documentDirectory + "save.json", { encoding: EncodingType.Base64 })
                .catch(e => { Program.log = Program.log + "read failed: " + e.message() + "\n"; return ""; });
            requestTrackingPermissionsAsync().then(p => { Program.log = Program.log + "tracking " + p.status + "\n"; return p; });
        }

        public static function id(): string { return getAdvertisingId() ?? "none"; }
        public static function text(): string { return Program.log; }
        public static function requests(): string { return Screens.takeRequests(); }
        public static function answer(id: int, json: string, error: string) { Bridge.answer(id, json, error); }
    }
}
""";

    [Fact]
    public void PickersFilesAndTrackingAskTheHostAsExpoDoes()
    {
        using ASLScript script = ASLScript.Forge(FilesSource, new ASLOptions { FileName = "expo-files.asl" });
        script.Call("Files.Program.start");
        script.RunEventLoop();
        var calls = Requests(script, "Files.Program.requests").ToDictionary(c => c["method"]!.ToString());

        // MediaTypeOptions.All is both kinds; the folder is the one the host set
        JsonObject library = (JsonObject)calls["picker.library"]["args"]!;
        Assert.Equal("[\"images\",\"videos\"]", library["mediaTypes"]!.ToJsonString());
        Assert.Equal(0.5, library["quality"]!.GetValue<double>());
        Assert.Equal("application/pdf", calls["picker.documents"]["args"]!["type"]!.ToString());
        Assert.Equal(1, calls["files.upload"]["args"]!["uploadType"]!.GetValue<int>());
        Assert.Equal("avatar", calls["files.upload"]["args"]!["fieldName"]!.ToString());
        Assert.Equal("file:///data/documents/save.json", calls["files.readAsString"]["args"]!["uri"]!.ToString());
        Assert.Equal("base64", calls["files.readAsString"]["args"]!["encoding"]!.ToString());

        Answer(script, calls["picker.library"], "{\"canceled\":false,\"assets\":[{\"uri\":\"file:///data/cache/a.jpg\",\"width\":512,\"height\":512}]}", "", "Files.Program.answer");
        Answer(script, calls["picker.documents"], "{\"canceled\":true,\"assets\":null}", "", "Files.Program.answer");
        Answer(script, calls["files.upload"], "{\"status\":201,\"headers\":{},\"body\":\"ok\"}", "", "Files.Program.answer");
        Answer(script, calls["files.readAsString"], "null", "File 'save.json' does not exist", "Files.Program.answer");
        Answer(script, calls["permissions.request"], "{\"status\":\"granted\",\"granted\":true,\"canAskAgain\":true,\"expires\":\"never\"}", "", "Files.Program.answer");

        // A permission's answer reads the advertising identifier again
        JsonObject read = Requests(script, "Files.Program.requests").Single(c => c["method"]!.ToString() == "tracking.advertisingId");
        Answer(script, read, "\"6D92078A-8246-4BA4-AE5B-76104861E7DC\"", "", "Files.Program.answer");
        Assert.Equal("6D92078A-8246-4BA4-AE5B-76104861E7DC", script.Call<string>("Files.Program.id"));

        Assert.Equal("""
            picked file:///data/cache/a.jpg 512
            documents canceled true
            uploaded 201 ok
            read failed: File 'save.json' does not exist
            tracking granted
            """.ReplaceLineEndings("\n"), script.Call<string>("Files.Program.text").ReplaceLineEndings("\n").TrimEnd());
    }

    private const string RadioSource = """
module Radio
{
    import { Bridge, Subscription } from Expo;
    import { Screens } from React;
    import { watchPositionAsync, getCurrentPositionAsync, Accuracy, LocationObject } from Expo.Location;
    import { BleManager, Device, Characteristic, BleError } from Expo.Ble;

    public class Program
    {
        public static log: string = "";
        public static watch: Subscription = null;
        public static beats: Subscription = null;

        public static function add(s: string) { Program.log = Program.log + s + "\n"; }

        public static function start()
        {
            getCurrentPositionAsync({ accuracy: Accuracy.High }).then(at => { Program.add("here " + at.coords.latitude); return at; });
            watchPositionAsync({ distanceInterval: 10 }, at => { Program.add("moved " + at.coords.longitude); })
                .then(sub => { Program.watch = sub; return sub; });
            const manager = new BleManager();
            manager.startDeviceScan(["180d"], null, (error, device) => { Program.add("seen " + device.name + " " + device.rssi); });
            manager.connectToDevice("AA:BB").then(d => { Program.add("connected " + d.id + " mtu " + d.mtu); return d; });
            Program.beats = manager.monitorCharacteristicForDevice("AA:BB", "180d", "2a37", (error, c) => { Program.add("beat " + c.value); });
            manager.readCharacteristicForDevice("AA:BB", "180d", "2a38").catch(e => { Program.add("failed " + (e is BleError)); return null; });
        }

        public static function stop() { Program.watch.remove(); Program.beats.remove(); }
        public static function text(): string { return Program.log; }
        public static function requests(): string { return Screens.takeRequests(); }
        public static function answer(id: int, json: string, error: string) { Bridge.answer(id, json, error); }
        public static function emit(name: string, json: string) { Bridge.emit(name, json); }
    }
}
""";

    [Fact]
    public void LocationAndBluetoothAskTheHostAsExpoAndBlePlxDo()
    {
        using ASLScript script = ASLScript.Forge(RadioSource, new ASLOptions { FileName = "expo-radio.asl" });
        script.Call("Radio.Program.start");
        script.RunEventLoop();
        var calls = Requests(script, "Radio.Program.requests").ToDictionary(c => c["method"]!.ToString());

        Assert.Equal(4, calls["location.current"]["args"]!["accuracy"]!.GetValue<int>());
        Assert.Equal(10, calls["location.watch"]["args"]!["distanceInterval"]!.GetValue<double>());
        // Short UUIDs made whole, as react-native-ble-plx does
        Assert.Equal("[\"0000180d-0000-1000-8000-00805f9b34fb\"]", calls["ble.startScan"]["args"]!["uuids"]!.ToJsonString());
        Assert.Equal("00002a37-0000-1000-8000-00805f9b34fb", calls["ble.monitor"]["args"]!["characteristic"]!.ToString());

        const string Answer_ = "Radio.Program.answer";
        Answer(script, calls["location.current"], "{\"coords\":{\"latitude\":47.0,\"longitude\":28.8},\"timestamp\":1}", "", Answer_);
        Answer(script, calls["location.watch"], "5", "", Answer_);
        Answer(script, calls["ble.startScan"], "null", "", Answer_);
        Answer(script, calls["ble.connect"], "{\"id\":\"AA:BB\",\"name\":\"Heart\",\"mtu\":185}", "", Answer_);
        Answer(script, calls["ble.monitor"], "null", "", Answer_);
        Answer(script, calls["ble.read"], "null", "The characteristic was not found", Answer_);

        script.Call("Radio.Program.emit", "location:5", "{\"coords\":{\"latitude\":47.1,\"longitude\":28.9},\"timestamp\":2}");
        script.Call("Radio.Program.emit", "ble.scan", "{\"id\":\"AA:BB\",\"name\":\"Heart\",\"rssi\":-60}");
        script.Call("Radio.Program.emit", "ble.value", "{\"deviceID\":\"AA:BB\",\"serviceUUID\":\"0000180d-0000-1000-8000-00805f9b34fb\",\"uuid\":\"00002a37-0000-1000-8000-00805f9b34fb\",\"value\":\"AEg=\"}");
        script.Call("Radio.Program.emit", "ble.value", "{\"deviceID\":\"CC:DD\",\"serviceUUID\":\"0000180d-0000-1000-8000-00805f9b34fb\",\"uuid\":\"00002a37-0000-1000-8000-00805f9b34fb\",\"value\":\"other\"}");
        script.Call("Radio.Program.stop");
        script.RunEventLoop();
        var stopped = Requests(script, "Radio.Program.requests").Select(c => c["method"]!.ToString()).ToList();
        Assert.Contains("location.unwatch", stopped);
        Assert.Contains("ble.unmonitor", stopped);

        Assert.Equal("""
            here 47.0
            connected AA:BB mtu 185
            failed true
            moved 28.9
            seen Heart -60
            beat AEg=
            """.ReplaceLineEndings("\n"), script.Call<string>("Radio.Program.text").ReplaceLineEndings("\n").TrimEnd());
    }

    // The script's requests since last taken: the Expo calls among them
    private static IEnumerable<JsonObject> Requests(ASLScript script, string from = "Example.Program.requests")
    {
        string text = script.Call<string>(from);
        if (string.IsNullOrEmpty(text)) return [];
        return JsonNode.Parse(text)!.AsArray().OfType<JsonObject>().Where(r => r["op"]?.ToString() == "expo").ToList();
    }

    private static void Answer(ASLScript script, JsonObject call, string json, string error = "", string to = "Example.Program.answer")
    {
        script.Call(to, call["id"]!.GetValue<int>(), json, error);
        script.RunEventLoop();
    }
}
