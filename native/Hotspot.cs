using System;
using System.Text;
using System.Threading;
using Windows.Foundation;
using System.Web.Script.Serialization;
using Windows.Networking.Connectivity;
using Windows.Networking.NetworkOperators;

internal static class Hotspot
{
    static object Unavailable(string message)
    {
        return new { available = false, enabled = (bool?)null, clients = 0, busy = false, error = message };
    }

    static string Message(string status)
    {
        switch (status) {
            case "DisabledByGroupPolicy": return "系统策略已禁用热点";
            case "DisabledByHardwareLimitation": return "无线网卡不支持热点";
            case "DisabledBySystemCapability": return "Windows 未授权热点控制";
            case "DisabledByOperator":
            case "EntitlementCheckFailure": return "运营商未允许共享";
            case "WiFiDeviceOff": return "请先打开 Wi-Fi";
            case "BluetoothDeviceOff": return "请先打开蓝牙";
            case "OperationInProgress": return "热点正在切换";
            default: return "当前网络无法共享";
        }
    }

    static object Read(NetworkOperatorTetheringManager manager, string error)
    {
        var state = manager.TetheringOperationalState;
        if (state == TetheringOperationalState.Unknown) return Unavailable(error ?? "暂时无法读取热点");
        bool busy = state == TetheringOperationalState.InTransition;
        bool? enabled = busy ? (bool?)null : state == TetheringOperationalState.On;
        uint clients = enabled == true ? manager.ClientCount : 0;
        return new { available = true, enabled, clients, busy, error };
    }

    static object Run(string command)
    {
        if (command != "status" && command != "on" && command != "off")
            return Unavailable("无效的热点操作");
        var profile = NetworkInformation.GetInternetConnectionProfile();
        if (profile == null) return Unavailable("请先连接网络");
        var capability = NetworkOperatorTetheringManager.GetTetheringCapabilityFromConnectionProfile(profile);
        if (capability != TetheringCapability.Enabled) return Unavailable(Message(capability.ToString()));
        var manager = NetworkOperatorTetheringManager.CreateFromConnectionProfile(profile);
        if (manager == null) return Unavailable("暂时无法读取热点");
        if (command == "status") return Read(manager, null);

        // Reuse Windows' saved hotspot settings. Never read or return its password.
        var want = command == "on" ? TetheringOperationalState.On : TetheringOperationalState.Off;
        var current = manager.TetheringOperationalState;
        if (current == want || current == TetheringOperationalState.InTransition ||
            current == TetheringOperationalState.Unknown) return Read(manager, null);
        var action = command == "on" ? manager.StartTetheringAsync() : manager.StopTetheringAsync();
        for (int i = 0; action.Status == AsyncStatus.Started && i < 200; ++i)
            Thread.Sleep(100);
        if (action.Status == AsyncStatus.Started) {
            action.Cancel();
            return Read(manager, "热点操作超时");
        }
        if (action.Status != AsyncStatus.Completed) return Read(manager, "热点切换失败");
        var result = action.GetResults();
        string error = null;
        if (result.Status != TetheringOperationStatus.Success && manager.TetheringOperationalState != want)
            error = Message(result.Status.ToString());
        return Read(manager, error);
    }

    static void Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        var json = new JavaScriptSerializer();
        string command;
        while ((command = Console.ReadLine()) != null) {
            object data;
            try { data = Run(command); }
            catch (UnauthorizedAccessException) { data = Unavailable("Windows 未授权热点控制"); }
            catch (Exception) { data = Unavailable("热点暂不可用"); }
            Console.WriteLine(json.Serialize(data));
        }
    }
}
