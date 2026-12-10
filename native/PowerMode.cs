using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

internal static class PowerMode
{
    [StructLayout(LayoutKind.Sequential)]
    private struct SystemPowerStatus
    {
        public byte ACLineStatus, BatteryFlag, BatteryLifePercent, SystemStatusFlag;
        public uint BatteryLifeTime, BatteryFullLifeTime;
    }

    [DllImport("kernel32.dll")]
    private static extern bool GetSystemPowerStatus(out SystemPowerStatus status);
    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr address);
    [DllImport("powrprof.dll")]
    private static extern uint PowerGetActiveScheme(IntPtr root, out IntPtr scheme);
    [DllImport("powrprof.dll")]
    private static extern uint PowerReadFriendlyName(IntPtr root, IntPtr scheme, IntPtr group,
        IntPtr setting, [Out] byte[] buffer, ref uint length);
    [DllImport("powrprof.dll")]
    private static extern uint PowerGetActualOverlayScheme(out Guid overlay);
    [DllImport("powrprof.dll")]
    private static extern uint PowerGetEffectiveOverlayScheme(out Guid overlay);

    [UnmanagedFunctionPointer(CallingConvention.Winapi)]
    private delegate void ModeCallback(int mode, IntPtr context);
    [DllImport("powrprof.dll")]
    private static extern int PowerRegisterForEffectivePowerModeNotifications(
        uint version, ModeCallback callback, IntPtr context, out IntPtr registration);
    [DllImport("powrprof.dll")]
    private static extern int PowerUnregisterFromEffectivePowerModeNotifications(IntPtr registration);

    private static readonly string[] Modes = {
        "节电模式", "更长的续航时间", "平衡", "更好的性能", "最佳性能", "游戏模式", "混合现实"
    };
    private static readonly ManualResetEvent InitialMode = new ManualResetEvent(false);
    private static volatile int currentMode = -1;
    // The native registration retains the delegate for the lifetime of the process.
    private static readonly ModeCallback OnMode = delegate(int mode, IntPtr context) {
        currentMode = mode;
        InitialMode.Set();
    };

    private static IntPtr Subscribe()
    {
        try {
            IntPtr handle;
            for (uint version = 2; version > 0; version--) {
                if (PowerRegisterForEffectivePowerModeNotifications(version, OnMode,
                        IntPtr.Zero, out handle) >= 0) {
                    InitialMode.WaitOne(500);
                    return handle;
                }
            }
        } catch (EntryPointNotFoundException) { }
        return IntPtr.Zero;
    }

    private static string Scheme(out Guid active)
    {
        active = Guid.Empty;
        IntPtr pointer;
        if (PowerGetActiveScheme(IntPtr.Zero, out pointer) != 0 || pointer == IntPtr.Zero) return "未知";
        try {
            active = (Guid)Marshal.PtrToStructure(pointer, typeof(Guid));
            return Name(pointer);
        } finally { LocalFree(pointer); }
    }

    private static string Name(IntPtr pointer)
    {
            uint length = 0;
            PowerReadFriendlyName(IntPtr.Zero, pointer, IntPtr.Zero, IntPtr.Zero, null, ref length);
            if (length > 0 && length <= 65536) {
                byte[] buffer = new byte[length];
                if (PowerReadFriendlyName(IntPtr.Zero, pointer, IntPtr.Zero, IntPtr.Zero,
                        buffer, ref length) == 0) {
                    string name = Encoding.Unicode.GetString(buffer, 0, (int)length).TrimEnd('\0');
                    if (!String.IsNullOrWhiteSpace(name)) return name;
                }
            }
            return "未知";
    }

    [DllImport("powrprof.dll")]
    private static extern uint PowerSetActiveOverlayScheme(ref Guid overlay);
    [DllImport("powrprof.dll")]
    private static extern uint PowerEnumerate(IntPtr root, IntPtr scheme, IntPtr subgroup,
        uint access, uint index, IntPtr buffer, ref uint length);
    [DllImport("powrprof.dll")]
    private static extern uint PowerSetActiveScheme(IntPtr root, ref Guid scheme);
    [DllImport("powrprof.dll")]
    private static extern uint PowerReadDCValueIndex(IntPtr root, ref Guid scheme, ref Guid subgroup,
        ref Guid setting, out uint value);
    [DllImport("powrprof.dll")]
    private static extern uint PowerWriteDCValueIndex(IntPtr root, ref Guid scheme, ref Guid subgroup,
        ref Guid setting, uint value);
    private static Guid SaverGroup = new Guid("de830923-a562-41af-a086-e3a2c6bad2da");
    private static Guid Threshold = new Guid("e69653ca-cf7f-4f05-aa73-cb833fa90ad4");
    private static readonly Dictionary<string,Guid> Profiles = new Dictionary<string,Guid> {
        {"efficiency", new Guid("961cc777-2547-4f9d-8174-7d86181b8a7a")},
        {"balanced", Guid.Empty},
        {"performance", new Guid("ded574b5-45a0-4f42-8737-46345c09c238")}
    };
    private static Dictionary<string,string> Plans()
    {
        var plans = new Dictionary<string,string>();
        IntPtr ptr = Marshal.AllocHGlobal(16);
        try {
            for (uint i = 0; i < 256; i++) {
                uint length = 16;
                if (PowerEnumerate(IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 16, i, ptr, ref length) != 0 || length != 16) break;
                Guid id = (Guid)Marshal.PtrToStructure(ptr, typeof(Guid));
                plans[id.ToString()] = Name(ptr);
            }
        } finally { Marshal.FreeHGlobal(ptr); }
        return plans;
    }

    private static string Selected()
    {
        Guid profile;
        try {
            if (PowerGetActualOverlayScheme(out profile) == 0) {
                foreach (var entry in Profiles) if (profile == entry.Value) return entry.Key;
                if (profile == new Guid("3af9b8d9-7c97-431d-ad78-34a8bfea439f")) return "balanced";
            }
        } catch (EntryPointNotFoundException) { }
        return null;
    }

    private static int Overlay(bool effective)
    {
        Guid id;
        try {
            uint result = effective ? PowerGetEffectiveOverlayScheme(out id) : PowerGetActualOverlayScheme(out id);
            if (result != 0) return -1;
        } catch (EntryPointNotFoundException) { return -1; }
        switch (id.ToString("D")) {
            case "961cc777-2547-4f9d-8174-7d86181b8a7a": return 1;
            case "3af9b8d9-7c97-431d-ad78-34a8bfea439f": return 3;
            case "ded574b5-45a0-4f42-8737-46345c09c238": return 4;
            // A zero GUID means no overlay. It does not identify the active plan or mode.
            default: return -1;
        }
    }

    private static Dictionary<string,object> Read()
    {
        SystemPowerStatus status;
        bool known = GetSystemPowerStatus(out status);
        bool battery = known && status.BatteryFlag != 128;
        bool saver = known && status.SystemStatusFlag == 1;
        int effective = Overlay(true), actual = Overlay(false);
        int mode = currentMode;
        string source;
        if (mode >= 0 && mode < Modes.Length) {
            source = effective == mode || actual == mode ? "系统有效模式与电源滑块" : "系统有效电源模式";
        } else if (saver) {
            mode = 0;
            source = "系统节电状态";
        } else if (effective >= 0) {
            mode = effective;
            source = "系统生效的电源滑块";
        } else if (actual >= 0) {
            mode = actual;
            source = "系统电源滑块";
        } else {
            mode = -1;
            source = "系统未提供工作模式";
        }
        Guid active;
        string name = Scheme(out active);
        uint threshold;
        int? autoSaver = battery && active != Guid.Empty &&
            PowerReadDCValueIndex(IntPtr.Zero, ref active, ref SaverGroup, ref Threshold, out threshold) == 0 &&
            threshold <= 100 ? (int?)threshold : null;
        var data = new Dictionary<string, object> {
            { "plans", Plans() }, { "schemeId", active.ToString() }, { "threshold", autoSaver },
            { "profile", Selected() },
            { "mode", mode >= 0 ? Modes[mode] : "未知" },
            { "source", source },
            { "scheme", name },
            { "ac", known && status.ACLineStatus <= 1 ? (bool?)(status.ACLineStatus == 1) : null },
            { "percent", battery && status.BatteryLifePercent <= 100 ? (int?)status.BatteryLifePercent : null },
            { "saver", known ? (bool?)saver : null },
            { "minutes", battery && status.ACLineStatus == 0 && status.BatteryLifeTime != UInt32.MaxValue
                ? (int?)Math.Ceiling(status.BatteryLifeTime / 60.0) : null }
        };
        if (!known || status.ACLineStatus > 1) data["error"] = "无法确定当前供电来源";
        return data;
    }

    private static object Apply(string action, string id, string expected)
    {
        var data = Read();
        if (action == "list") return data;
        Guid active = new Guid((string)data["schemeId"]);
        Guid target;
        uint value, result;
        string field;
        if (active == Guid.Empty || expected != active.ToString()) {
            data["error"] = "电源计划已变化，请重试。";
            return data;
        }
        if (action == "mode" && data["profile"] != null && !Object.Equals(data["saver"], true)
                && Profiles.TryGetValue(id, out target)) {
            field = "profile";
            result = PowerSetActiveOverlayScheme(ref target);
        } else if (action == "scheme" && ((Dictionary<string,string>)data["plans"]).ContainsKey(id)) {
            field = "schemeId";
            target = new Guid(id);
            result = PowerSetActiveScheme(IntPtr.Zero, ref target);
        } else if (action == "threshold" && data["threshold"] != null && UInt32.TryParse(id, out value) && value <= 100) {
            field = "threshold";
            result = PowerWriteDCValueIndex(IntPtr.Zero, ref active, ref SaverGroup, ref Threshold, value);
            if (result == 0) {
                Guid now;
                Scheme(out now);
                if (active == now) result = PowerSetActiveScheme(IntPtr.Zero, ref active);
                else result = 1;
            }
        } else {
            data["error"] = "当前电源状态不支持此操作。";
            return data;
        }
        for (int i = 0; i < 5; ++i) {
            if (result == 0) Thread.Sleep(120);
            data = Read();
            if (result != 0 || Convert.ToString(data[field]) == id) break;
        }
        if (result != 0 || Convert.ToString(data[field]) != id)
            data["error"] = "Windows 未确认更改，已显示实际电源设置。";
        return data;
    }

    private static void Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        var json = new JavaScriptSerializer();
        IntPtr registration = Subscribe();
        try {
            string line;
            while ((line = Console.ReadLine()) != null) {
                try {
                    var request = json.Deserialize<Dictionary<string, object>>(line);
                    object action, id, scheme;
                    request.TryGetValue("action", out action);
                    request.TryGetValue("id", out id);
                    request.TryGetValue("scheme", out scheme);
                    Console.WriteLine(json.Serialize(Apply(action as string, id as string ?? "", scheme as string)));
                } catch (Exception) {
                    Console.WriteLine(json.Serialize(new { error = "无法读取电源状态" }));
                }
            }
        } finally {
            if (registration != IntPtr.Zero) PowerUnregisterFromEffectivePowerModeNotifications(registration);
        }
    }
}
