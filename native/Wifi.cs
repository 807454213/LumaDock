using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Xml;

internal static class Wifi
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Adapter {
        public Guid Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Description;
        public uint State;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Network {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Profile;
        public uint Length;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 32)] public byte[] Ssid;
        public uint BssType, BssCount, Connectable, Reason, PhyCount;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 8)] public uint[] Phys;
        public uint MorePhy, Quality, Secure, Auth, Cipher, Flags, Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Connection {
        public uint Mode;
        public IntPtr Profile, Ssid, Bssids;
        public uint BssType, Flags;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Notification {
        public uint Source, Code;
        public Guid AdapterId;
        public uint Size;
        public IntPtr Data;
    }
    delegate void Notify(ref Notification data, IntPtr context);
    [DllImport("wlanapi.dll")] static extern uint WlanOpenHandle(uint version, IntPtr reserved, out uint negotiated, out IntPtr client);
    [DllImport("wlanapi.dll")] static extern uint WlanCloseHandle(IntPtr client, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern void WlanFreeMemory(IntPtr memory);
    [DllImport("wlanapi.dll")] static extern uint WlanEnumInterfaces(IntPtr client, IntPtr reserved, out IntPtr list);
    [DllImport("wlanapi.dll")] static extern uint WlanGetAvailableNetworkList(IntPtr client, ref Guid id, uint flags, IntPtr reserved, out IntPtr list);
    [DllImport("wlanapi.dll")] static extern uint WlanConnect(IntPtr client, ref Guid id, ref Connection parameters, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern uint WlanDisconnect(IntPtr client, ref Guid id, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern uint WlanScan(IntPtr client, ref Guid id, IntPtr ssid, IntPtr ie, IntPtr reserved);
    [DllImport("wlanapi.dll")] static extern uint WlanRegisterNotification(IntPtr client, uint source, bool ignoreDuplicates,
        Notify callback, IntPtr context, IntPtr reserved, out uint previous);

    static readonly IntPtr None = IntPtr.Zero;
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer { RecursionLimit = 8 };
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

    sealed class Request {
        public string action { get; set; }
        public string id { get; set; }
        public string password { get; set; }
    }

    sealed class Item {
        internal Guid adapter;
        internal Network network;
        internal string hex;
        public string id, name, security;
        public uint signal;
        public bool connected, saved, secure, needsPassword, unsupported;
    }

    sealed class Failure : Exception {
        internal Failure(string code) : base(code) {}
    }

    static void Check(uint code) {
        switch (code) {
            case 0: return;
            case 5: throw new Failure("access-denied");
            case 1062: throw new Failure("service-stopped");
            case 1168: throw new Failure("not-found");
            case 0x80342002: throw new Failure("radio-off");
            default: throw new Failure("wlan-" + code);
        }
    }

    // Both native list types start with a count and an index. Copy before releasing the allocation.
    static List<T> ReadList<T>(IntPtr list) where T : struct {
        try {
            var rows = new List<T>();
            int count = Marshal.ReadInt32(list);
            int size = Marshal.SizeOf(typeof(T));
            for (int i = 0; i < count; i++)
                rows.Add((T)Marshal.PtrToStructure(IntPtr.Add(list, checked(8 + i * size)), typeof(T)));
            return rows;
        } finally { WlanFreeMemory(list); }
    }

    static List<Adapter> Adapters(IntPtr client) {
        IntPtr list;
        Check(WlanEnumInterfaces(client, None, out list));
        var adapters = ReadList<Adapter>(list);
        if (adapters.Count == 0) throw new Failure("no-adapter");
        return adapters;
    }

    static string Security(uint auth) {
        switch (auth) {
            case 1: return "Open";
            case 3: return "WPA-Enterprise";
            case 4: return "WPA-Personal";
            case 6: return "WPA2-Enterprise";
            case 7: return "WPA2-Personal";
            case 8: case 11: return "WPA3-Enterprise";
            case 9: return "WPA3-Personal";
            case 10: return "OWE";
            default: return "Other";
        }
    }

    static Item Describe(Guid adapter, Network network) {
        var bytes = network.Ssid.Take((int)network.Length).ToArray();
        var hex = BitConverter.ToString(bytes).Replace("-", "");
        var identity = adapter.ToString("N") + ":" + hex + ":" + network.Auth + ":" + network.Cipher + ":" + network.Secure;
        string id, name;
        using (var hash = SHA256.Create())
            id = BitConverter.ToString(hash.ComputeHash(Encoding.ASCII.GetBytes(identity))).Replace("-", "");
        try { name = Utf8.GetString(bytes); }
        catch (DecoderFallbackException) { name = Encoding.GetEncoding(936).GetString(bytes); }
        name = new string(name.Select(c => char.IsControl(c) ? '\uFFFD' : c).ToArray());
        bool saved = (network.Flags & 2) != 0 && !String.IsNullOrEmpty(network.Profile);
        bool secure = network.Secure != 0;
        bool personal = (network.Auth == 4 || network.Auth == 7 || network.Auth == 9)
            && (network.Cipher == 4 || (network.Cipher == 2 && network.Auth != 9));
        bool open = !secure && network.Auth == 1 && network.Cipher == 0;
        bool unsupported = network.Connectable == 0 || (!saved && !open && !(secure && personal));
        return new Item {
            adapter = adapter, network = network, hex = hex, id = id, name = name,
            connected = (network.Flags & 1) != 0, saved = saved, signal = Math.Min(100u, network.Quality),
            security = network.Auth == 1 && secure ? "WEP" : Security(network.Auth),
            secure = secure, needsPassword = !saved && !unsupported && secure, unsupported = unsupported
        };
    }

    static List<Item> ListNetworks(IntPtr client, List<Adapter> adapters) {
        var rows = new List<Item>();
        uint lastError = 0;
        int successes = 0;
        foreach (var adapter in adapters) {
            var id = adapter.Id;
            IntPtr list;
            uint code = WlanGetAvailableNetworkList(client, ref id, 0, None, out list);
            if (code != 0) { lastError = code; continue; }
            successes++;
            foreach (var network in ReadList<Network>(list)) {
                if (network.BssType != 1 || network.Length == 0 || network.Length > 32) continue;
                rows.Add(Describe(id, network));
            }
        }
        if (successes == 0) Check(lastError);
        return rows.OrderByDescending(i => i.connected).ThenByDescending(i => i.saved)
            .ThenByDescending(i => i.signal).ThenBy(i => i.name)
            .GroupBy(i => i.id).Select(g => g.First()).ToList();
    }

    static void Scan(IntPtr client, List<Adapter> adapters) {
        const uint acm = 8, scanComplete = 7, scanFailed = 8;
        var waiting = new HashSet<Guid>(adapters.Select(a => a.Id));
        uint previous, lastError = 0;
        using (var done = new ManualResetEvent(false)) {
            Notify callback = delegate(ref Notification note, IntPtr context) {
                if (note.Source != acm || (note.Code != scanComplete && note.Code != scanFailed)) return;
                lock (waiting) {
                    waiting.Remove(note.AdapterId);
                    if (waiting.Count == 0) done.Set();
                }
            };
            Check(WlanRegisterNotification(client, acm, false, callback, None, None, out previous));
            try {
                int accepted = 0;
                foreach (var adapter in adapters) {
                    var id = adapter.Id;
                    uint code = WlanScan(client, ref id, None, None, None);
                    if (code == 0) { accepted++; continue; }
                    lastError = code;
                    lock (waiting) {
                        waiting.Remove(id);
                        if (waiting.Count == 0) done.Set();
                    }
                }
                if (accepted == 0) Check(lastError);
                done.WaitOne(4000);
            } finally {
                WlanRegisterNotification(client, 0, false, null, None, None, out previous);
                GC.KeepAlive(callback);
            }
        }
    }

    // A temporary WLAN profile never enters the Windows profile store. Use the raw SSID
    // in hex so even a non-UTF8 network name retains its exact identity.
    static string TemporaryProfile(Item item, string password) {
        string auth = "open", cipher = "none", shared = "";
        if (item.needsPassword) {
            if (String.IsNullOrEmpty(password)) throw new Failure("password-required");
            bool hexKey = password.Length == 64 && password.All(Uri.IsHexDigit) && item.network.Auth != 9;
            if (!hexKey && (password.Length < 8 || password.Length > 63 || password.Any(char.IsControl)))
                throw new Failure("invalid-password");
            try { XmlConvert.VerifyXmlChars(password); }
            catch (XmlException) { throw new Failure("invalid-password"); }
            auth = item.network.Auth == 9 ? "WPA3SAE" : item.network.Auth == 7 ? "WPA2PSK" : "WPAPSK";
            cipher = item.network.Cipher == 2 ? "TKIP" : "AES";
            shared = "<sharedKey><keyType>" + (hexKey ? "networkKey" : "passPhrase") +
                "</keyType><protected>false</protected><keyMaterial>" + SecurityElement.Escape(password) +
                "</keyMaterial></sharedKey>";
        }
        return "<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">" +
            "<name>Luma-" + item.id.Substring(0, 16) + "</name><SSIDConfig><SSID><hex>" + item.hex +
            "</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>manual</connectionMode>" +
            "<MSM><security><authEncryption><authentication>" + auth + "</authentication><encryption>" + cipher +
            "</encryption><useOneX>false</useOneX></authEncryption>" + shared + "</security></MSM></WLANProfile>";
    }

    static void Connect(IntPtr client, Item item, string password) {
        if (item.unsupported) throw new Failure("unsupported");
        var request = new Connection { Mode = item.saved ? 0u : 1u, BssType = 1 };
        request.Profile = Marshal.StringToCoTaskMemUni(item.saved ? item.network.Profile : TemporaryProfile(item, password));
        try { Check(WlanConnect(client, ref item.adapter, ref request, None)); }
        finally { Marshal.ZeroFreeCoTaskMemUnicode(request.Profile); }
    }

    static object Execute(Request request) {
        if (request == null || !new[] {"list", "scan", "connect", "disconnect"}.Contains(request.action))
            throw new Failure("invalid-command");
        uint version;
        IntPtr client;
        Check(WlanOpenHandle(2, None, out version, out client));
        var items = new List<Item>();
        try {
            var adapters = Adapters(client);
            if (request.action == "scan") Scan(client, adapters);
            items = ListNetworks(client, adapters);
            if (request.action == "list" || request.action == "scan") return new { items };
            bool connecting = request.action == "connect";
            var item = items.FirstOrDefault(i => i.id == request.id);
            if (!connecting && String.IsNullOrEmpty(request.id)) {
                if (items.Count(i => i.connected) > 1) throw new Failure("id-required");
                item = items.FirstOrDefault(i => i.connected);
            }
            if (item == null) throw new Failure("not-found");
            if (connecting && item.connected) return new { items };
            if (!connecting && !item.connected) throw new Failure("not-connected");
            if (connecting) Connect(client, item, request.password);
            else Check(WlanDisconnect(client, ref item.adapter, None));
            request.password = null;

            // WlanConnect and WlanDisconnect only start a request. Confirm the target
            // network on the same adapter before reporting a successful operation.
            var elapsed = Stopwatch.StartNew();
            do {
                Thread.Sleep(350);
                var current = Adapters(client);
                items = ListNetworks(client, current);
                bool matched = connecting
                    ? items.Any(i => i.id == item.id && i.connected)
                    : current.Any(a => a.Id == item.adapter && a.State == 4)
                      && !items.Any(i => i.adapter == item.adapter && i.connected);
                if (matched) return new { items };
            } while (elapsed.ElapsedMilliseconds < 15000);
            throw new Failure(connecting ? "connect-timeout" : "disconnect-timeout");
        } catch (Failure error) {
            return new { items, error = error.Message };
        } finally { WlanCloseHandle(client, None); }
    }

    static void Main() {
        Console.InputEncoding = new UTF8Encoding(false);
        Console.OutputEncoding = new UTF8Encoding(false);
        string line;
        while ((line = Console.ReadLine()) != null) {
            try {
                if (line.Length > 16384) throw new Failure("invalid-command");
                var request = Json.Deserialize<Request>(line);
                line = null;
                Console.WriteLine(Json.Serialize(Execute(request)));
            } catch (Failure error) {
                Console.WriteLine(Json.Serialize(new { items = new object[0], error = error.Message }));
            } catch {
                // Never write raw requests, SSIDs, profile XML or exceptions to diagnostics.
                Console.WriteLine("{\"items\":[],\"error\":\"operation-failed\"}");
            }
        }
    }
}
