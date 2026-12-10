using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Windows.Devices.Bluetooth;
using Windows.Devices.Enumeration;
using System.Web.Script.Serialization;

internal static class Bluetooth
{
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct DeviceInfo {
        internal uint size;
        internal ulong address;
        internal uint deviceClass;
        internal int connected, remembered, authenticated;
        // Two SYSTEMTIME structures, each 8 x WORD.
        internal uint seen1, seen2, seen3, seen4, used1, used2, used3, used4;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=248)] internal string name;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Search {
        internal uint size;
        internal int authenticated, remembered, unknown, connected, inquiry;
        internal byte timeout;
        internal IntPtr radio;
    }
    [DllImport("bthprops.cpl", SetLastError=true)] static extern IntPtr BluetoothFindFirstDevice(ref Search search, ref DeviceInfo info);
    [DllImport("bthprops.cpl", SetLastError=true)] static extern bool BluetoothFindNextDevice(IntPtr cursor, ref DeviceInfo info);
    [DllImport("bthprops.cpl")] static extern bool BluetoothFindDeviceClose(IntPtr cursor);
    [DllImport("bthprops.cpl")] static extern uint BluetoothAuthenticateDeviceEx(IntPtr parent, IntPtr radio, ref DeviceInfo device, IntPtr oob, int protection);

    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class Enumerator {}
    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevices {
        void EnumAudioEndpoints(int flow, uint mask, out IEndpoints collection);
        void GetDefaultAudioEndpoint(int flow, int role, out IDevice device);
        void GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IDevice device);
    }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEndpoints {
        void GetCount(out uint count);
        void Item(uint index, out IDevice device);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevice {
        void Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object instance);
        void OpenPropertyStore(uint mode, out IntPtr store);
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
        void GetState(out uint state);
    }
    [ComImport, Guid("2A07407E-6497-4A18-9787-32F79BD0D98F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ITopology {
        void GetConnectorCount(out uint count);
        void GetConnector(uint index, out IConnector connector);
    }
    [ComImport, Guid("9C2C4058-23F5-41DE-877A-DF3AF236A09E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IConnector {
        void GetConnectorType(out int type);
        void GetDataFlow(out int direction);
        void ConnectTo(IConnector connector);
        void Disconnect();
        void IsConnected(out int value);
        void GetConnectedTo(out IConnector connector);
        void GetConnectorIdConnectedTo([MarshalAs(UnmanagedType.LPWStr)] out string id);
        void GetDeviceIdConnectedTo([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    [StructLayout(LayoutKind.Sequential)]
    struct KsProperty {
        internal Guid set;
        internal uint id, flags;
    }
    [ComImport, Guid("28F54685-06FD-11D2-B27A-00A0C9223196"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IKsControl {
        [PreserveSig] int KsProperty(ref KsProperty request, uint size, IntPtr data, uint dataSize, out uint returned);
    }
    sealed class Item {
        public string id, name, kind;
        public bool paired, connected, canConnect, canDisconnect, canPair;
        internal DeviceInfo info;
        internal readonly List<string> filters = new List<string>();
    }
    static string Kind(uint cod)
    {
        switch ((cod >> 8) & 31) {
            case 1: return "computer";
            case 2: return "phone";
            case 4: return "audio";
            case 5: return "input";
            default: return "other";
        }
    }
    static void Release(object target) { if (target != null) Marshal.ReleaseComObject(target); }

    static void LoadEndpoints(List<Item> items)
    {
        IDevices devices = null;
        IEndpoints endpoints = null;
        try {
            devices = (IDevices)new Enumerator();
            devices.EnumAudioEndpoints(2, 9, out endpoints); // render + capture, active + unplugged
            uint count;
            endpoints.GetCount(out count);
            for (uint i = 0; i < count; ++i) {
                IDevice endpoint = null;
                IConnector connector = null;
                object topology = null;
                try {
                    endpoints.Item(i, out endpoint);
                    Guid guid = typeof(ITopology).GUID;
                    endpoint.Activate(ref guid, 23, IntPtr.Zero, out topology);
                    ((ITopology)topology).GetConnector(0, out connector);
                    string filter;
                    connector.GetDeviceIdConnectedTo(out filter);
                    if (filter == null || (filter.IndexOf("BTHENUM", StringComparison.OrdinalIgnoreCase) < 0 &&
                        filter.IndexOf("BTHHFENUM", StringComparison.OrdinalIgnoreCase) < 0)) continue;
                    foreach (Item item in items) {
                        // Never associate by display name: two headsets can share the same name.
                        if (!item.paired || filter.IndexOf(item.id, StringComparison.OrdinalIgnoreCase) < 0) continue;
                        if (!item.filters.Contains(filter)) item.filters.Add(filter);
                        item.kind = "audio";
                        item.canConnect = !item.connected;
                        item.canDisconnect = item.connected;
                    }
                } catch (COMException) { /* Endpoint disappeared or lacks topology. */ }
                finally { Release(connector); Release(topology); Release(endpoint); }
            }
        } finally { Release(endpoints); Release(devices); }
    }

    static readonly Dictionary<string,DeviceInformation> nearby = new Dictionary<string,DeviceInformation>();
    static DateTime expires;

    static void ReadBle(List<Item> items, bool scan)
    {
        string selector = BluetoothLEDevice.GetDeviceSelectorFromPairingState(!scan);
        string[] fields = { "System.Devices.Aep.IsConnected", "System.Devices.Aep.DeviceAddress",
            "System.Devices.Aep.Bluetooth.Le.Appearance" };
        var operation = DeviceInformation.FindAllAsync(selector, fields, DeviceInformationKind.AssociationEndpoint);
        for (int i = 0; operation.Status == Windows.Foundation.AsyncStatus.Started && i < (scan ? 220 : 90); ++i) Thread.Sleep(20);
        if (operation.Status != Windows.Foundation.AsyncStatus.Completed) { operation.Cancel(); return; }
        foreach (DeviceInformation device in operation.GetResults()) {
            string id = "ble:" + device.Id;
            if (scan) {
                if (!string.IsNullOrWhiteSpace(device.Name) && device.Pairing.CanPair) nearby[id] = device;
                continue;
            }
            nearby.Remove(id);
            object address, connected, appearance;
            device.Properties.TryGetValue(fields[0], out connected);
            device.Properties.TryGetValue(fields[1], out address);
            device.Properties.TryGetValue(fields[2], out appearance);
            string key = (Convert.ToString(address) ?? "").Replace(":", "").Replace("-", "").ToUpperInvariant();
            if (key.Length == 12 && items.Exists(x => x.id == key)) continue;
            items.Add(new Item { id = id,
                name = string.IsNullOrWhiteSpace(device.Name) ? "低功耗蓝牙设备" : device.Name,
                kind = (Convert.ToInt32(appearance) >> 6) == 15 ? "input" : "ble",
                paired = true, connected = connected is bool && (bool)connected });
        }
    }

    static List<Item> Read(bool scan)
    {
        var search = new Search { size = (uint)Marshal.SizeOf(typeof(Search)), authenticated = 1,
            remembered = 1, unknown = 1, connected = 1, inquiry = scan ? 1 : 0, timeout = 4 };
        var info = new DeviceInfo { size = (uint)Marshal.SizeOf(typeof(DeviceInfo)) };
        var items = new List<Item>();
        IntPtr cursor = BluetoothFindFirstDevice(ref search, ref info);
        if (cursor == IntPtr.Zero) {
            int error = Marshal.GetLastWin32Error();
            if (error != 259 && error != 0) throw new InvalidOperationException("无法读取蓝牙设备，请检查蓝牙开关和适配器。");
        } else try {
            do {
                if (info.address == 0) continue;
                string id = info.address.ToString("X12", CultureInfo.InvariantCulture);
                if (items.Exists(x => x.id == id)) continue;
                bool paired = info.authenticated != 0;
                items.Add(new Item { id = id, name = string.IsNullOrWhiteSpace(info.name) ? "未命名蓝牙设备" : info.name.Trim(),
                    kind = Kind(info.deviceClass), paired = paired, connected = info.connected != 0,
                    canPair = !paired && info.connected == 0, info = info });
            } while (BluetoothFindNextDevice(cursor, ref info));
        } finally { BluetoothFindDeviceClose(cursor); }
        try { LoadEndpoints(items); } catch (COMException) { /* Bluetooth remains usable if Core Audio is stopped. */ }
        try {
            if (scan || DateTime.UtcNow >= expires) nearby.Clear();
            ReadBle(items, false);
            if (scan) {
                expires = DateTime.UtcNow.AddMinutes(2);
                ReadBle(items, true);
            }
            foreach (var pair in nearby)
                if (!items.Exists(x => x.id == pair.Key))
                    items.Add(new Item { id = pair.Key, name = pair.Value.Name, kind = "ble", canPair = true });
        } catch (Exception) { /* BLE enumeration is optional on older Windows versions. */ }
        items.Sort((a, b) => a.connected != b.connected ? b.connected.CompareTo(a.connected) :
            a.paired != b.paired ? b.paired.CompareTo(a.paired) : string.Compare(a.name, b.name, StringComparison.CurrentCulture));
        return items;
    }

    static bool RequestAudio(Item item, bool connect)
    {
        IDevices devices = null;
        bool accepted = false;
        try {
            devices = (IDevices)new Enumerator();
            foreach (string filter in item.filters) {
                IDevice driver = null;
                object instance = null;
                try {
                    devices.GetDevice(filter, out driver);
                    Guid iid = typeof(IKsControl).GUID;
                    driver.Activate(ref iid, 23, IntPtr.Zero, out instance);
                    var property = new KsProperty { set = new Guid("7FA06C40-B8F6-4C7E-8556-E8C33A12E54D"),
                        id = connect ? 0u : 1u, flags = 1 }; // ksmedia.h, KSPROPERTY_TYPE_GET
                    uint returned;
                    if (((IKsControl)instance).KsProperty(ref property, (uint)Marshal.SizeOf(typeof(KsProperty)),
                            IntPtr.Zero, 0, out returned) >= 0) accepted = true;
                } catch (COMException) { /* Try other audio profiles of this same device. */ }
                finally { Release(instance); Release(driver); }
            }
        } finally { Release(devices); }
        return accepted;
    }

    static object Run(Dictionary<string, string> request)
    {
        string action, id;
        request.TryGetValue("action", out action);
        request.TryGetValue("id", out id);
        var items = Read(action == "scan");
        if (action == "list" || action == "scan") return new { items };
        Item target = items.Find(x => x.id == id);
        if (target == null) return new { items, error = "设备不在列表中，请重新搜索。" };
        if (action == "pair") {
            if (!target.canPair) return new { items, error = "此设备无需配对。" };
            // No out-of-band secret or custom callback: Windows owns the confirmation UI.
            DeviceInformation le;
            if (nearby.TryGetValue(id, out le)) {
                var operation = le.Pairing.PairAsync();
                for (int i = 0; operation.Status == Windows.Foundation.AsyncStatus.Started && i < 750; ++i) Thread.Sleep(100);
                if (operation.Status != Windows.Foundation.AsyncStatus.Completed) {
                    operation.Cancel();
                    return new { items, error = "配对未完成或已取消。" };
                }
                var status = operation.GetResults().Status;
                if (status != DevicePairingResultStatus.Paired && status != DevicePairingResultStatus.AlreadyPaired)
                    return new { items, error = "配对未完成，请检查设备并在 Windows 中确认。" };
                nearby.Remove(id);
            } else {
                uint code = BluetoothAuthenticateDeviceEx(IntPtr.Zero, IntPtr.Zero, ref target.info, IntPtr.Zero, 255);
                if (code != 0) return new { items, error = code == 1223 ? "已取消配对。" : "配对未完成，请让设备进入配对模式后重试。" };
            }
        } else if (action == "connect" || action == "disconnect") {
            if (!target.paired) return new { items, error = "请先配对设备。" };
            if (target.connected == (action == "connect")) return new { items };
            if (target.filters.Count == 0 || !RequestAudio(target, action == "connect"))
                return new { items, error = "此设备或驱动不支持直接连接控制，请使用 Windows 蓝牙设置。" };
        } else return new { items, error = "不支持的蓝牙操作。" };
        // Success from the driver means a request was accepted, not necessarily completed.
        for (int i = 0; i < 12; ++i) {
            Thread.Sleep(450);
            items = Read(false);
            target = items.Find(x => x.id == id);
            if (target != null && (action == "pair" ? target.paired : target.connected == (action == "connect"))) return new { items };
        }
        return new { items, error = "请求已发出，但尚未确认设备状态，请稍后刷新。" };
    }

    [MTAThread]
    static void Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        var json = new JavaScriptSerializer();
        string line;
        while ((line = Console.ReadLine()) != null) {
            try { Console.WriteLine(json.Serialize(Run(json.Deserialize<Dictionary<string, string>>(line)))); }
            catch (Exception e) {
                Console.WriteLine(json.Serialize(new { items = new object[0], error = e is InvalidOperationException ?
                    e.Message : "蓝牙操作失败，请检查适配器或前往 Windows 蓝牙设置。" }));
            }
        }
    }
}
