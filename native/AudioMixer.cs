using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;

internal static partial class Audio
{
    [ComImport, Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISessionManager {
        void GetAudioSessionControl();
        void GetSimpleAudioVolume();
        void GetSessionEnumerator(out ISessions sessions);
    }
    [ComImport, Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISessions {
        void GetCount(out int count);
        void GetSession(int index, [MarshalAs(UnmanagedType.IUnknown)] out object session);
    }
    [ComImport, Guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISessionControl {
        void GetState(out int state);
        void GetDisplayName();
        void SetDisplayName();
        void GetIconPath();
        void SetIconPath();
        void GetGroupingParam();
        void SetGroupingParam();
        void RegisterAudioSessionNotification();
        void UnregisterAudioSessionNotification();
        void GetSessionIdentifier([MarshalAs(UnmanagedType.LPWStr)] out string id);
        void GetSessionInstanceIdentifier();
        void GetProcessId(out uint pid);
        [PreserveSig] int IsSystemSoundsSession();
    }
    [ComImport, Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISimpleVolume {
        void SetMasterVolume(float value, IntPtr context);
        void GetMasterVolume(out float value);
        void SetMute([MarshalAs(UnmanagedType.Bool)] bool value, IntPtr context);
        void GetMute([MarshalAs(UnmanagedType.Bool)] out bool value);
    }

    class AppLevel {
        public string id, name;
        public int value;
        public bool muted, active;
    }

    static string SetInputMute(IDevices devices, string id, string value)
    {
        IDevice device = null;
        object instance = null;
        bool mute;
        try {
            devices.GetDefaultAudioEndpoint(Capture, Multimedia, out device);
            string current;
            device.GetId(out current);
            if (current != id || !Boolean.TryParse(value, out mute)) return "默认麦克风已更改，请重试。";
            Guid iid = typeof(IAudioEndpointVolume).GUID;
            device.Activate(ref iid, AllContexts, IntPtr.Zero, out instance);
            ((IAudioEndpointVolume)instance).SetMute(mute, IntPtr.Zero);
            return null;
        } catch (COMException) { return "无法设置麦克风静音，请检查设备。"; }
        finally { Release(instance); Release(device); }
    }

    static AppLevel Session(object session, string action, string target, string value)
    {
        var control = (ISessionControl)session;
        var volume = (ISimpleVolume)session;
        int state;
        control.GetState(out state);
        if (state == 2) return null;
        string name = "系统声音", id = "system";
        if (control.IsSystemSoundsSession() != 0) {
            uint pid;
            control.GetProcessId(out pid);
            string key;
            control.GetSessionIdentifier(out key);
            if (pid == 0) { id = "session:" + key; name = "音频应用"; }
            else {
                using (var process = Process.GetProcessById((int)pid)) {
                    name = process.ProcessName;
                    // Sessions from multiple tabs and processes of the same app move together.
                    try { id = "app:" + process.MainModule.FileName.ToLowerInvariant(); }
                    catch (System.ComponentModel.Win32Exception) { id = "pid:" + pid; }
                }
            }
        }
        int level;
        bool mute;
        if (id == target) {
            if (action == "app-volume" && Int32.TryParse(value, out level) && level >= 0 && level <= 100)
                volume.SetMasterVolume(level / 100f, IntPtr.Zero);
            if (action == "app-mute" && Boolean.TryParse(value, out mute)) volume.SetMute(mute, IntPtr.Zero);
        }
        float scalar;
        volume.GetMasterVolume(out scalar);
        volume.GetMute(out mute);
        return new AppLevel { name = name, id = id, value = (int)Math.Round(scalar * 100),
            muted = mute, active = state == 1 };
    }

    static object Mixer(IDevices devices, string action, string target, string value)
    {
        var apps = new Dictionary<string, AppLevel>();
        IEndpoints endpoints = null;
        string error = null;
        try {
            devices.EnumAudioEndpoints(Render, Active, out endpoints);
            uint count;
            endpoints.GetCount(out count);
            for (uint i = 0; i < count; i++) {
                IDevice device = null;
                object manager = null;
                ISessions sessions = null;
                try {
                    endpoints.Item(i, out device);
                    Guid iid = typeof(ISessionManager).GUID;
                    device.Activate(ref iid, AllContexts, IntPtr.Zero, out manager);
                    ((ISessionManager)manager).GetSessionEnumerator(out sessions);
                    int length;
                    sessions.GetCount(out length);
                    for (int j = 0; j < length; j++) {
                        object session = null;
                        try {
                            sessions.GetSession(j, out session);
                            AppLevel current = Session(session, action, target, value);
                            if (current == null) continue;
                            AppLevel previous;
                            if (!apps.TryGetValue(current.id, out previous) || (current.active && !previous.active))
                                apps[current.id] = current;
                        } catch (ArgumentException) { /* Process exited during enumeration. */ }
                        catch (InvalidOperationException) { /* Process no longer available. */ }
                        catch (COMException) { if (action != "list") error = "部分会话无法调节，请重试。"; }
                        finally { Release(session); }
                    }
                } catch (COMException) { error = "部分播放设备无法访问。"; }
                finally { Release(sessions); Release(manager); Release(device); }
            }
        } finally { Release(endpoints); }
        if (action != "list" && (target == null || !apps.ContainsKey(target))) error = "应用已退出或音频会话已变更。";
        return new { sessions = apps.Values.OrderByDescending(a => a.active).ThenBy(a => a.name).ToArray(), mixerError = error };
    }
}
