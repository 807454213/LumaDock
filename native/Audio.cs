using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

internal static class Audio
{
    const int Render = 0, Capture = 1, ConsoleRole = 0, Multimedia = 1, Communications = 2;
    const uint Active = 1, AllContexts = 23;

    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class Enumerator {}
    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevices {
        void EnumAudioEndpoints(int flow, uint mask, out IEndpoints collection);
        void GetDefaultAudioEndpoint(int flow, int role, out IDevice device);
    }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEndpoints {
        void GetCount(out uint count);
        void Item(uint index, out IDevice device);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevice {
        void Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object instance);
        void OpenPropertyStore(uint mode, out IPropertyStore store);
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    [StructLayout(LayoutKind.Sequential)]
    struct PropertyKey {
        public Guid format;
        public uint index;
    }
    [StructLayout(LayoutKind.Explicit, Size=24)]
    struct PropVariant {
        [FieldOffset(0)] public ushort type;
        [FieldOffset(8)] public IntPtr value;
    }
    [DllImport("ole32.dll")] static extern int PropVariantClear(ref PropVariant value);
    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
    }
    [ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMeter {
        void GetPeakValue(out float value);
    }

    // Windows' non-public policy interface. Only SetDefaultEndpoint is invoked.
    [ComImport, Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")]
    class PolicyClient {}
    [ComImport, Guid("F8679F50-850A-41CF-9C72-430F290290C8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPolicyConfig {
        void GetMixFormat();
        void GetDeviceFormat();
        void ResetDeviceFormat();
        void SetDeviceFormat();
        void GetProcessingPeriod();
        void SetProcessingPeriod();
        void GetShareMode();
        void SetShareMode();
        void GetPropertyValue();
        void SetPropertyValue();
        void SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
    }

    class Item {
        public string id, name;
        public bool active, playing;
    }
    sealed class DefaultInput : Item {
        public int? volume;
        public bool? muted;
    }
    static void Release(object value) { if (value != null) Marshal.ReleaseComObject(value); }

    static string GetDefault(IDevices devices, int flow, int role)
    {
        IDevice device = null;
        try {
            devices.GetDefaultAudioEndpoint(flow, role, out device);
            string id;
            device.GetId(out id);
            return id;
        } catch (COMException e) {
            if (e.ErrorCode == unchecked((int)0x80070490)) return null; // E_NOTFOUND
            throw;
        } finally { Release(device); }
    }

    static string FriendlyName(IDevice device, int flow)
    {
        IPropertyStore store = null;
        var key = new PropertyKey { format = new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"), index = 14 };
        var value = new PropVariant();
        try {
            device.OpenPropertyStore(0, out store);
            store.GetValue(ref key, out value);
            string name = value.type == 31 ? Marshal.PtrToStringUni(value.value) : null;
            if (!string.IsNullOrWhiteSpace(name)) return name.Trim();
        } catch (COMException) { /* Retain the endpoint even if it has no display name. */ }
        finally { PropVariantClear(ref value); Release(store); }
        return flow == Capture ? "麦克风" : "音频输出";
    }

    static List<Item> Read(IDevices devices, int flow, bool inputPage)
    {
        string current = GetDefault(devices, flow, Multimedia);
        var items = new List<Item>();
        var meters = new Dictionary<Item, IMeter>();
        IEndpoints endpoints = null;
        try {
            devices.EnumAudioEndpoints(flow, Active, out endpoints);
            uint count;
            endpoints.GetCount(out count);
            for (uint i = 0; i < count; ++i) {
                IDevice device = null;
                object control = null;
                try {
                    endpoints.Item(i, out device);
                    string id;
                    device.GetId(out id);
                    Item item = inputPage && flow == Capture && id == current ? new DefaultInput() : new Item();
                    item.id = id;
                    item.name = FriendlyName(device, flow);
                    item.active = id == current;
                    items.Add(item);
                    // Read the Windows volume setting only. Never open a capture stream or
                    // sample a microphone peak meter. Also skip playback meters on this page.
                    var mic = item as DefaultInput;
                    if (mic != null) {
                        var volumeId = typeof(IAudioEndpointVolume).GUID;
                        device.Activate(ref volumeId, AllContexts, IntPtr.Zero, out control);
                        EndpointVolume.Read((IAudioEndpointVolume)control, out mic.volume, out mic.muted);
                    }
                    if (flow == Capture || inputPage) continue;
                    var guid = typeof(IMeter).GUID;
                    device.Activate(ref guid, AllContexts, IntPtr.Zero, out control);
                    meters.Add(item, (IMeter)control);
                    control = null; // The dictionary now owns this reference.
                } catch (COMException) { /* Device removed or driver does not expose this control. */ }
                finally { Release(control); Release(device); }
            }
            // Sample all outputs together over several audio periods.
            for (int sample = 0; sample < 5 && meters.Count > 0; ++sample) {
                if (sample > 0) Thread.Sleep(15);
                foreach (var pair in meters) {
                    if (pair.Key.playing) continue;
                    try {
                        float peak;
                        pair.Value.GetPeakValue(out peak);
                        pair.Key.playing = peak > 0.0001f;
                    } catch (COMException) { /* Endpoint unplugged during sampling. */ }
                }
            }
        } finally {
            foreach (var meter in meters.Values) Release(meter);
            Release(endpoints);
        }
        // Assign duplicate labels in stable endpoint order before moving the default to the top.
        foreach (var group in items.GroupBy(x => x.name, StringComparer.OrdinalIgnoreCase).Where(g => g.Count() > 1)) {
            int number = 0;
            foreach (var item in group.OrderBy(x => x.id, StringComparer.Ordinal))
                item.name += " · " + (++number);
        }
        return items.OrderByDescending(x => x.active).ThenBy(x => x.name, StringComparer.CurrentCultureIgnoreCase).ToList();
    }

    static string Select(IDevices devices, int flow, string id)
    {
        IPolicyConfig policy = null;
        string label = flow == Capture ? "默认输入设备" : "默认播放设备";
        try {
            string previousComm = GetDefault(devices, flow, Communications);
            policy = (IPolicyConfig)new PolicyClient();
            if (GetDefault(devices, flow, ConsoleRole) != id) policy.SetDefaultEndpoint(id, ConsoleRole);
            if (GetDefault(devices, flow, Multimedia) != id) policy.SetDefaultEndpoint(id, Multimedia);
            for (int i = 0; i < 10; ++i) {
                if (GetDefault(devices, flow, Multimedia) == id && GetDefault(devices, flow, ConsoleRole) == id) break;
                Thread.Sleep(50);
            }
            // If Windows followed the new endpoint automatically, preserve the
            // old communications route. Don't override unrelated external changes.
            if (previousComm != null && previousComm != id && GetDefault(devices, flow, Communications) == id)
                policy.SetDefaultEndpoint(previousComm, Communications);
            if (GetDefault(devices, flow, Communications) != previousComm)
                return "通信设备发生变化，请在 Windows 声音设置中核对。";
            if (GetDefault(devices, flow, Multimedia) != id || GetDefault(devices, flow, ConsoleRole) != id)
                return "未能确认新的" + label + "，请检查设备连接。";
            return null;
        } catch (Exception) {
            return "Windows 未能切换" + label + "，请在系统声音设置中选择。";
        } finally { Release(policy); }
    }

    static List<Item> Endpoints(IDevices devices, int flow, bool inputPage, bool select, string id, out string error)
    {
        error = null;
        try {
            var items = Read(devices, flow, inputPage);
            if (!select) return items;
            // SetDefaultEndpoint infers direction from the ID. Re-check it after hot-plug.
            if (!items.Exists(x => x.id == id)) {
                error = "所选设备已不可用，请刷新列表。";
                return items;
            }
            error = Select(devices, flow, id);
            return Read(devices, flow, inputPage);
        } catch (COMException) {
            error = flow == Capture ? "无法读取输入设备，请检查设备连接。" : "无法读取播放设备，请检查设备连接。";
            return new List<Item>();
        }
    }

    static object Run(Dictionary<string, string> request)
    {
        string action, id, page;
        request.TryGetValue("action", out action);
        request.TryGetValue("id", out id);
        bool inputPage = request.TryGetValue("page", out page) && page == "input";
        IDevices devices = null;
        try {
            devices = (IDevices)new Enumerator();
            string error, inputError;
            var items = Endpoints(devices, Render, inputPage, action == "select", id, out error);
            var inputs = Endpoints(devices, Capture, inputPage, action == "select-input", id, out inputError);
            if (action != "list" && action != "select" && action != "select-input") error = "不支持的音频操作。";
            return new { items, inputs, error, inputError };
        } finally { Release(devices); }
    }

    [MTAThread]
    static void Main()
    {
        PipeConsole.Connect();
        var json = new JavaScriptSerializer();
        string line;
        while ((line = Console.ReadLine()) != null) {
            try { Console.WriteLine(json.Serialize(Run(json.Deserialize<Dictionary<string,string>>(line)))); }
            catch (Exception) {
                Console.WriteLine(json.Serialize(new { items = new object[0], error = "无法读取音频设备，请检查 Windows 音频服务。" }));
            }
        }
    }
}
