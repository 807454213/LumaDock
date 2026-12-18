using System;
using System.Runtime.InteropServices;

[ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
internal interface IAudioEndpointVolume
{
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

internal static class EndpointVolume
{
    public static void Read(IAudioEndpointVolume endpoint, out int? volume, out bool? muted)
    {
        float scalar;
        bool silence;
        endpoint.GetMasterVolumeLevelScalar(out scalar);
        volume = (int)Math.Round(scalar * 100.0, MidpointRounding.AwayFromZero);
        endpoint.GetMute(out silence);
        muted = silence;
    }
}
