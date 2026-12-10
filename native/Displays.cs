using System;
using System.Collections.Generic;
using System.Linq;
using System.Management;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

internal static class Displays
{
    const string Scope = @"root\WMI";
    const byte Luminance = 0x10;
    const uint InterfaceName = 1, Primary = 1;
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer { RecursionLimit = 6 };

    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Monitor {
        public int Size;
        public Rect Bounds, Work;
        public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct DisplayDevice {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
        public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Path;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Physical {
        public IntPtr Handle;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
    }

    delegate bool MonitorCallback(IntPtr handle, IntPtr dc, IntPtr rect, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorCallback callback, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr handle, ref Monitor info);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevices(string name, uint index, ref DisplayDevice info, uint flags);
    [DllImport("dxva2.dll")] static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr monitor, out uint count);
    [DllImport("dxva2.dll")] static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr monitor, uint count, [Out] Physical[] physical);
    [DllImport("dxva2.dll")] static extern bool DestroyPhysicalMonitor(IntPtr handle);
    [DllImport("dxva2.dll")] static extern bool GetMonitorBrightness(IntPtr handle, out uint min, out uint value, out uint max);
    [DllImport("dxva2.dll")] static extern bool SetMonitorBrightness(IntPtr handle, uint value);
    [DllImport("dxva2.dll")] static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr handle, byte code, out uint type, out uint value, out uint max);
    [DllImport("dxva2.dll")] static extern bool SetVCPFeature(IntPtr handle, byte code, uint value);

    sealed class Request {
        public string action { get; set; }
        public string id { get; set; }
        public int? value { get; set; }
        public int? delta { get; set; }
    }

    sealed class Panel {
        public string id, name, method;
        public bool primary, @internal, writable;
        public int? value;
        internal string instance, methodsPath;
        // Dxva2 can issue zero as a valid physical monitor handle.
        internal IntPtr? handle;
        internal uint min, max;
        internal bool useVcp;
        internal byte[] levels;

        internal bool ReadExternal() {
            uint raw, kind;
            if (!handle.HasValue) return false;
            if (!useVcp && GetMonitorBrightness(handle.Value, out min, out raw, out max) && max > min && raw >= min && raw <= max) {
                value = (int)Math.Round(100.0 * (raw - min) / (max - min));
                return true;
            }
            min = 0;
            if (!GetVCPFeatureAndVCPFeatureReply(handle.Value, Luminance, out kind, out raw, out max) ||
                max == 0 || raw > max) return false;
            useVcp = true;
            value = (int)Math.Round(100.0 * raw / max);
            return true;
        }

        internal bool ReadInternal() {
            int? actual = null;
            Query("WmiMonitorBrightness", delegate(ManagementObject row) {
                if (String.Equals(instance, (string)row["InstanceName"], StringComparison.OrdinalIgnoreCase))
                    actual = Convert.ToInt32(row["CurrentBrightness"]);
            });
            value = actual;
            return actual.HasValue;
        }

        internal bool WriteInternal(int target) {
            using (var panel = new ManagementObject(methodsPath))
            using (var input = panel.GetMethodParameters("WmiSetBrightness")) {
                input["Timeout"] = (uint)0;
                input["Brightness"] = (byte)target;
                using (var result = panel.InvokeMethod("WmiSetBrightness", input, null)) {
                    // Some drivers expose a void method. A missing result still needs a readback.
                    if (result != null) foreach (PropertyData property in result.Properties) {
                        if (property.Name != "ReturnValue" || property.Value == null) continue;
                        if (property.Value is bool) return (bool)property.Value;
                        return Convert.ToUInt32(property.Value) == 0;
                    }
                }
            }
            return true;
        }

        internal string Set(int target) {
            if (!writable || !value.HasValue) return "not-writable";
            if (value == target) return null;
            bool accepted;
            if (@internal) {
                if (levels != null && levels.Length != 0)
                    target = levels.OrderBy(level => Math.Abs(level - target)).First();
                accepted = WriteInternal(target);
            } else {
                uint raw = min + (uint)Math.Round((max - min) * (target / 100.0));
                target = (int)Math.Round(100.0 * (raw - min) / (max - min));
                accepted = useVcp ? SetVCPFeature(handle.Value, Luminance, raw) : SetMonitorBrightness(handle.Value, raw);
                if (!accepted && !useVcp && min == 0) accepted = SetVCPFeature(handle.Value, Luminance, raw);
            }
            bool read = false;
            foreach (int delay in new[] { 90, 170, 300, 480 }) {
                Thread.Sleep(delay);
                read = @internal ? ReadInternal() : ReadExternal();
                if (read && value == target) return accepted ? null : "write-failed";
            }
            if (!read) { value = null; writable = false; }
            return accepted ? "readback-mismatch" : "write-failed";
        }
    }

    static void Query(string table, Action<ManagementObject> visit) {
        try {
            using (var search = new ManagementObjectSearcher(Scope, "SELECT * FROM " + table + " WHERE Active = TRUE"))
            using (var rows = search.Get())
                foreach (ManagementObject row in rows) using (row) visit(row);
        } catch (ManagementException) { }
        catch (UnauthorizedAccessException) { }
        catch (COMException) { }
    }

    // WMI appends a target index to the PnP instance. GDI supplies the same PnP
    // path with '#' separators and a GUID suffix through EDD_GET_DEVICE_INTERFACE_NAME.
    static string DeviceId(string path) {
        if (path.StartsWith(@"\\?\")) {
            var parts = path.Substring(4).Split('#');
            return String.Join(@"\", parts.Take(3)).ToUpperInvariant();
        }
        int index = path.LastIndexOf('_');
        int target;
        if (index >= 0 && Int32.TryParse(path.Substring(index + 1), out target)) path = path.Substring(0, index);
        return path.ToUpperInvariant();
    }

    static Panel GetPanel(Dictionary<string, Panel> panels, string path) {
        string id = DeviceId(path);
        Panel panel;
        if (!panels.TryGetValue(id, out panel)) {
            string[] parts = id.Split('\\');
            panel = new Panel { id = id, name = parts.Length >= 2 ? parts[1] : id };
            panels.Add(id, panel);
        }
        return panel;
    }

    static Dictionary<string, Panel> WmiPanels() {
        var panels = new Dictionary<string, Panel>(StringComparer.OrdinalIgnoreCase);
        Query("WmiMonitorConnectionParams", delegate(ManagementObject row) {
            var p = GetPanel(panels, (string)row["InstanceName"]);
            uint tech = Convert.ToUInt32(row["VideoOutputTechnology"]);
            p.@internal = tech == 0x80000000 || tech == 6 || tech == 11 || tech == 13;
        });
        Query("WmiMonitorID", delegate(ManagementObject row) {
            var p = GetPanel(panels, (string)row["InstanceName"]);
            var text = row["UserFriendlyName"] as ushort[];
            if (text == null) return;
            string name = new string(text.TakeWhile(n => n != 0).Select(n => (char)n).ToArray()).Trim();
            if (name.Length > 0) p.name = name;
        });
        Query("WmiMonitorBrightness", delegate(ManagementObject row) {
            var p = GetPanel(panels, (string)row["InstanceName"]);
            p.instance = (string)row["InstanceName"];
            p.@internal = true;
            p.value = Convert.ToInt32(row["CurrentBrightness"]);
            p.levels = row["Level"] as byte[];
        });
        Query("WmiMonitorBrightnessMethods", delegate(ManagementObject row) {
            var p = GetPanel(panels, (string)row["InstanceName"]);
            if (String.Equals(p.instance, (string)row["InstanceName"], StringComparison.OrdinalIgnoreCase))
                p.methodsPath = row.Path.Path;
        });
        return panels;
    }

    static void AddDesktop(IntPtr monitor, Dictionary<string, Panel> panels, List<IntPtr> handles) {
        var info = new Monitor { Size = Marshal.SizeOf(typeof(Monitor)) };
        if (!GetMonitorInfo(monitor, ref info)) return;
        var group = new List<Panel>();
        var device = new DisplayDevice { Size = Marshal.SizeOf(typeof(DisplayDevice)) };
        for (uint i = 0; EnumDisplayDevices(info.Device, i, ref device, InterfaceName); i++) {
            if ((device.Flags & 1) == 0 || String.IsNullOrEmpty(device.Path)) continue;
            group.Add(GetPanel(panels, device.Path));
        }
        if (group.Count == 0) {
            var fallback = GetPanel(panels, info.Device);
            fallback.name = "显示器 " + info.Device.Replace(@"\\.\DISPLAY", "");
            group.Add(fallback);
        }
        foreach (var p in group) p.primary = (info.Flags & Primary) != 0;
        if (group.All(p => p.@internal)) return;
        uint count;
        if (!GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, out count) || count == 0) return;
        var physical = new Physical[count];
        if (!GetPhysicalMonitorsFromHMONITOR(monitor, count, physical)) return;
        foreach (var p in physical) handles.Add(p.Handle);
        // Never send DDC to an arbitrary panel in a mirrored or tiled group.
        if (count == 1 && group.Count == 1) group[0].handle = physical[0].Handle;
        else foreach (var panel in group.Where(p => !p.@internal)) {
            var matches = physical.Where(p => String.Equals(p.Description, panel.name, StringComparison.OrdinalIgnoreCase)).ToArray();
            if (matches.Length == 1 && group.Count(p => p.name == panel.name) == 1) panel.handle = matches[0].Handle;
        }
    }

    static object Execute(Request request) {
        var handles = new List<IntPtr>();
        try {
            var panels = WmiPanels();
            var desktop = new List<IntPtr>();
            EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr handle, IntPtr dc, IntPtr rect, IntPtr data) {
                desktop.Add(handle);
                return true;
            }, IntPtr.Zero);
            foreach (var monitor in desktop) AddDesktop(monitor, panels, handles);
            var items = panels.Values.OrderByDescending(p => p.primary).ThenBy(p => p.name).ToArray();
            foreach (var p in items) {
                p.method = p.@internal ? "WMI" : "DDC/CI";
                p.writable = p.@internal ? p.value.HasValue && p.methodsPath != null : p.ReadExternal();
            }
            string error = null;
            if (request != null && (request.action == "set" || request.action == "adjust")) {
                bool relative = request.action == "adjust";
                var panel = relative ? items.FirstOrDefault(p => p.primary) : items.FirstOrDefault(p => p.id == request.id);
                if (panel == null) error = "not-found";
                else if (relative && (!request.delta.HasValue || request.delta == 0 || request.delta < -100 || request.delta > 100))
                    error = "invalid-value";
                else if (!relative && (!request.value.HasValue || request.value < 0 || request.value > 100))
                    error = "invalid-value";
                else if (!panel.writable || !panel.value.HasValue) error = "not-writable";
                else {
                    // Derive the target from this enumeration, not a cached UI value.
                    int target = relative ? Math.Max(0, Math.Min(100, panel.value.Value + request.delta.Value)) : request.value.Value;
                    try { error = panel.Set(target); }
                    catch (Exception) { error = "write-failed"; }
                }
            } else if (request == null || request.action != "list") error = "invalid-command";
            return new { items, error };
        } finally {
            foreach (var handle in handles) DestroyPhysicalMonitor(handle);
        }
    }

    [MTAThread]
    static void Main() {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        string line;
        while ((line = Console.ReadLine()) != null) {
            try { Console.WriteLine(Json.Serialize(Execute(Json.Deserialize<Request>(line)))); }
            catch { Console.WriteLine("{\"items\":[],\"error\":\"display-query-failed\"}"); }
        }
    }
}
