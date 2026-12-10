using System;
using System.Collections.Generic;
using System.Globalization;
using System.Management;
using System.Runtime.InteropServices;
using System.Text;
using System.Web.Script.Serialization;

internal static class Controls
{
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class MMDeviceEnumerator {}

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator {
        void EnumAudioEndpoints(int flow, uint stateMask, out IntPtr devices);
        void GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice {
        void Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object endpoint);
    }

    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioEndpointVolume {
        void RegisterControlChangeNotify(IntPtr callback);
        void UnregisterControlChangeNotify(IntPtr callback);
        void GetChannelCount(out uint count);
        void SetMasterVolumeLevel(float decibels, IntPtr context);
        void SetMasterVolumeLevelScalar(float scalar, IntPtr context);
        void GetMasterVolumeLevel(out float decibels);
        void GetMasterVolumeLevelScalar(out float scalar);
        void SetChannelVolumeLevel(uint channel, float decibels, IntPtr context);
        void SetChannelVolumeLevelScalar(uint channel, float scalar, IntPtr context);
        void GetChannelVolumeLevel(uint channel, out float decibels);
        void GetChannelVolumeLevelScalar(uint channel, out float scalar);
        void SetMute([MarshalAs(UnmanagedType.Bool)] bool muted, IntPtr context);
        void GetMute([MarshalAs(UnmanagedType.Bool)] out bool muted);
    }

    static void Audio(string command, int value, out int? volume, out bool? muted)
    {
        volume = null;
        muted = null;
        IMMDeviceEnumerator devices = null;
        IMMDevice device = null;
        object endpoint = null;
        try {
            // Resolve the default multimedia playback device afresh after USB/Bluetooth changes.
            devices = (IMMDeviceEnumerator)new MMDeviceEnumerator();
            devices.GetDefaultAudioEndpoint(0, 1, out device);
            var iid = typeof(IAudioEndpointVolume).GUID;
            device.Activate(ref iid, 23, IntPtr.Zero, out endpoint);
            var audio = (IAudioEndpointVolume)endpoint;
            if (command == "volume") audio.SetMasterVolumeLevelScalar(value / 100f, IntPtr.Zero);
            if (command == "mute") audio.SetMute(value != 0, IntPtr.Zero);
            float scalar;
            bool silence;
            audio.GetMasterVolumeLevelScalar(out scalar);
            volume = (int)Math.Round(scalar * 100.0, MidpointRounding.AwayFromZero);
            audio.GetMute(out silence);
            muted = silence;
        } finally {
            if (endpoint != null) Marshal.ReleaseComObject(endpoint);
            if (device != null) Marshal.ReleaseComObject(device);
            if (devices != null) Marshal.ReleaseComObject(devices);
        }
    }

    static object Run(string line)
    {
        int? volume = null;
        bool? muted = null;
        var errors = new List<string>();
        string[] parts = line.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
        string command = parts.Length == 0 ? "" : parts[0];
        int value = 0;
        bool valid = command == "get" && parts.Length == 1 ||
            (command == "volume" || command == "mute") && parts.Length == 2 &&
            int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out value) &&
            value >= 0 && value <= (command == "mute" ? 1 : 100);
        if (!valid) {
            command = "get";
            errors.Add("命令或数值无效");
        }
        try { Audio(command, value, out volume, out muted); }
        catch (Exception e) { errors.Add("音频控制不可用：" + e.Message); }
        return new { volume, muted, error = errors.Count == 0 ? null : string.Join("；", errors) };
    }

    [MTAThread]
    static void Main()
    {
        Console.InputEncoding = Console.OutputEncoding = new UTF8Encoding(false);
        var json = new JavaScriptSerializer();
        string line;
        while ((line = Console.ReadLine()) != null) Console.WriteLine(json.Serialize(Run(line)));
    }
}
